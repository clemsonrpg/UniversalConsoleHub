import type { ConnectedGamepadInfo, GamepadActionEvent, GamepadNavAction } from '../types/domain';
import {
  detectGlyphFamilyFromName,
  STANDARD_BUTTON_INDEX,
  type GamepadConfig,
  type StandardButtonSlot,
} from './types';

export function applyScaledRadialDeadzone(
  x: number,
  y: number,
  deadzone: number
): [number, number] {
  const dz = Math.max(0.05, Math.min(0.75, deadzone));
  const mag = Math.hypot(x, y);
  if (mag < dz || mag === 0) return [0, 0];
  const scaled = Math.max(0, Math.min(1, (mag - dz) / (1 - dz)));
  return [(x / mag) * scaled, (y / mag) * scaled];
}

/**
 * Dominant cardinal axis lock with release hysteresis so slight diagonal thumbstick tilts
 * never trigger two directions on the same frame. (W3C Gamepad API: -y is UP, +y is DOWN.)
 */
export function resolveCardinalStickBrowser(
  sx: number,
  sy: number,
  previous: GamepadNavAction | null
): GamepadNavAction | null {
  const actuate = 0.42;
  const release = 0.26;
  const mag = Math.hypot(sx, sy);

  if (mag < release) return null;

  if (previous) {
    const stillHeld =
      (previous === 'up' && sy < -release && Math.abs(sy) >= Math.abs(sx) * 0.85) ||
      (previous === 'down' && sy > release && Math.abs(sy) >= Math.abs(sx) * 0.85) ||
      (previous === 'left' && sx < -release && Math.abs(sx) >= Math.abs(sy) * 0.85) ||
      (previous === 'right' && sx > release && Math.abs(sx) >= Math.abs(sy) * 0.85);
    if (stillHeld) return previous;
  }

  if (mag < actuate) return null;

  if (Math.abs(sx) >= Math.abs(sy)) {
    return sx > 0 ? 'right' : 'left';
  }
  return sy < 0 ? 'up' : 'down';
}

export class ActionRepeatGate {
  private readonly states = new Map<GamepadNavAction, { firstAt: number; lastFiredAt: number }>();

  update(
    action: GamepadNavAction,
    pressed: boolean,
    repeatable: boolean,
    nowMs: number,
    delayMs: number,
    intervalMs: number
  ): { fire: boolean; repeated: boolean } {
    if (!pressed) {
      this.states.delete(action);
      return { fire: false, repeated: false };
    }
    const existing = this.states.get(action);
    if (!existing) {
      this.states.set(action, { firstAt: nowMs, lastFiredAt: nowMs });
      return { fire: true, repeated: false };
    }
    if (!repeatable) {
      return { fire: false, repeated: false };
    }
    if (nowMs - existing.firstAt >= delayMs && nowMs - existing.lastFiredAt >= intervalMs) {
      existing.lastFiredAt = nowMs;
      return { fire: true, repeated: true };
    }
    return { fire: false, repeated: false };
  }

  clear(): void {
    this.states.clear();
  }
}

export interface BrowserGamepadPollerCallbacks {
  onDevicesChanged: (devices: ConnectedGamepadInfo[]) => void;
  onAction: (event: GamepadActionEvent) => void;
  onScroll?: (deltaY: number) => void;
}

const REPEATABLE_ACTIONS = new Set<GamepadNavAction>([
  'up',
  'down',
  'left',
  'right',
  'prev_tab',
  'next_tab',
  'page_prev',
  'page_next',
]);

/**
 * Unified W3C Gamepad API poller (supports DirectInput/DualSense/DualShock/Switch Pro in WebView2
 * plus deterministic automated testing in Vitest/Playwright).
 * Automatically yields any controller slot already owned by native Windows XInput so a physical
 * Xbox/XInput controller NEVER double-fires actions.
 */
export class BrowserGamepadPoller {
  private readonly gates = new Map<number, ActionRepeatGate>();
  private readonly stickDirs = new Map<number, GamepadNavAction | null>();
  private lastDeviceSignature = '';
  private rafId: number | null = null;
  private suspended = false;
  private drainUntilMs = 0;

  constructor(
    private getConfig: () => GamepadConfig,
    private readonly callbacks: BrowserGamepadPollerCallbacks,
    private readonly getNativeOwnedSlots: () => ReadonlySet<number> = () => new Set()
  ) {}

  setSuspended(suspended: boolean): void {
    if (this.suspended && !suspended) {
      // 350ms input drain on resume after emulator exit
      this.drainUntilMs = performance.now() + 350;
    }
    this.suspended = suspended;
    if (suspended) {
      for (const gate of this.gates.values()) gate.clear();
      this.stickDirs.clear();
    }
  }

  start(): () => void {
    if (typeof window === 'undefined') return () => {};
    const onConnect = () => this.pollOnce(performance.now());
    const onDisconnect = () => this.pollOnce(performance.now());
    window.addEventListener('gamepadconnected', onConnect);
    window.addEventListener('gamepaddisconnected', onDisconnect);

    const tick = (now: number) => {
      this.pollOnce(now);
      this.rafId = window.requestAnimationFrame(tick);
    };
    this.rafId = window.requestAnimationFrame(tick);

    return () => {
      window.removeEventListener('gamepadconnected', onConnect);
      window.removeEventListener('gamepaddisconnected', onDisconnect);
      if (this.rafId !== null) {
        window.cancelAnimationFrame(this.rafId);
        this.rafId = null;
      }
      this.gates.clear();
      this.stickDirs.clear();
    };
  }

  pollOnce(nowMs: number): void {
    if (typeof navigator === 'undefined' || typeof navigator.getGamepads !== 'function') return;
    const config = this.getConfig();
    if (!config.enableBrowserFallback) return;

    const rawPads = navigator.getGamepads();
    const nativeSlots = this.getNativeOwnedSlots();
    const pageHidden = typeof document !== 'undefined' && document.visibilityState === 'hidden';
    const devices: ConnectedGamepadInfo[] = [];

    for (let i = 0; i < rawPads.length; i += 1) {
      const pad = rawPads[i];
      if (!pad || !pad.connected) {
        this.gates.delete(i);
        this.stickDirs.delete(i);
        continue;
      }
      const detectedFamily = detectGlyphFamilyFromName(pad.id);
      const glyphFamily =
        config.glyphOverride === 'auto' ? detectedFamily : config.glyphOverride;
      devices.push({
        slot: pad.index,
        name: pad.id || `Gamepad #${pad.index + 1}`,
        backend: 'browser_gamepad_api',
        glyphFamily,
        connected: true,
      });

      // CRITICAL: If native Rust XInput already owns this slot (or any XInput pad when native XInput is active),
      // DO NOT emit duplicate actions from WebView2's W3C Gamepad API!
      const isOwnedByNativeXInput =
        nativeSlots.has(pad.index) || (nativeSlots.size > 0 && detectedFamily === 'xbox');

      if (this.suspended || pageHidden || nowMs < this.drainUntilMs || isOwnedByNativeXInput) {
        this.gates.get(pad.index)?.clear();
        this.stickDirs.set(pad.index, null);
        continue;
      }

      let gate = this.gates.get(pad.index);
      if (!gate) {
        gate = new ActionRepeatGate();
        this.gates.set(pad.index, gate);
      }

      const [sx, sy] = applyScaledRadialDeadzone(
        pad.axes[0] ?? 0,
        pad.axes[1] ?? 0,
        config.deadzone
      );
      const stickDir = resolveCardinalStickBrowser(sx, sy, this.stickDirs.get(pad.index) ?? null);
      this.stickDirs.set(pad.index, stickDir);

      // Right analog stick smooth page scroll
      const [, rsy] = applyScaledRadialDeadzone(pad.axes[2] ?? 0, pad.axes[3] ?? 0, 0.28);
      if (Math.abs(rsy) > 0.15 && this.callbacks.onScroll) {
        const deltaY = Math.round(rsy * 22);
        if (deltaY !== 0) {
          this.callbacks.onScroll(deltaY);
        }
      }

      const isPressed = (idx: number) => {
        const btn = pad.buttons[idx];
        return Boolean(btn && (btn.pressed || btn.value > 0.55));
      };

      const pressedActions = new Set<GamepadNavAction>();
      if (isPressed(12) || stickDir === 'up') pressedActions.add('up');
      if (isPressed(13) || stickDir === 'down') pressedActions.add('down');
      if (isPressed(14) || stickDir === 'left') pressedActions.add('left');
      if (isPressed(15) || stickDir === 'right') pressedActions.add('right');

      for (const slot of Object.keys(STANDARD_BUTTON_INDEX) as StandardButtonSlot[]) {
        if (isPressed(STANDARD_BUTTON_INDEX[slot])) {
          pressedActions.add(config.buttonMap[slot]);
        }
      }

      const allPossible: GamepadNavAction[] = [
        'up',
        'down',
        'left',
        'right',
        'confirm',
        'back',
        'secondary',
        'context_menu',
        'prev_tab',
        'next_tab',
        'page_prev',
        'page_next',
        'quick_menu',
        'toggle_mode',
      ];
      for (const action of allPossible) {
        const res = gate.update(
          action,
          pressedActions.has(action),
          REPEATABLE_ACTIONS.has(action),
          nowMs,
          config.repeatDelayMs,
          config.repeatIntervalMs
        );
        if (res.fire) {
          this.callbacks.onAction({
            slot: pad.index,
            action,
            glyphFamily,
            repeated: res.repeated,
          });
        }
      }
    }

    const sig = JSON.stringify(devices.map((d) => `${d.slot}:${d.name}:${d.glyphFamily}`));
    if (sig !== this.lastDeviceSignature) {
      this.lastDeviceSignature = sig;
      this.callbacks.onDevicesChanged(devices);
    }
  }
}

import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it } from 'vitest';
import { App } from '../App';
import { createStatefulTestTransport } from '../test/mockTransport';

describe('UniversalXboxLivePage (Layer 1 — Frontend UI Unit)', () => {
  beforeEach(() => {
    window.__UCH_TEST_TRANSPORT__ = createStatefulTestTransport();
  });

  it('renders Gamercard, creates & switches profiles, separates native GPD vs manual achievements, and displays honest capability matrix', async () => {
    render(<App />);

    const navBtn = await screen.findByRole('button', { name: 'Universal Xbox Live' });
    fireEvent.click(navBtn);

    expect(await screen.findByRole('heading', { name: 'SpartanPrime' })).toBeInTheDocument();
    expect(screen.getByText('XUID E030000077AD8650')).toBeInTheDocument();
    expect(screen.getByText(/Nativo Xenia \(GPD\):/i)).toBeInTheDocument();

    // Create a second independent profile
    const gtInput = screen.getByPlaceholderText('Ex.: Spartan117');
    fireEvent.change(gtInput, { target: { value: 'ChiefSecond' } });
    fireEvent.click(screen.getByRole('button', { name: /Criar Perfil Xbox 360/i }));

    expect(await screen.findByRole('heading', { name: 'ChiefSecond' })).toBeInTheDocument();

    // Switch back to SpartanPrime to inspect native GPD achievements & add a manual Hub achievement
    const activateBtns = screen.getAllByRole('button', { name: /Ativar Perfil/i });
    expect(activateBtns[0]).toBeDefined();
    fireEvent.click(activateBtns[0]!);
    expect(await screen.findByRole('heading', { name: 'SpartanPrime' })).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: /Conquistas & G/i }));
    expect(await screen.findByText('Taking Inventory')).toBeInTheDocument();
    expect(screen.getAllByText('Nativo Xenia (GPD)').length).toBeGreaterThan(0);

    // Record an optional manual Hub achievement and confirm it is strictly badged as Registro Manual do Hub
    fireEvent.change(screen.getByPlaceholderText('Ex.: Halo 3'), { target: { value: 'Minecraft' } });
    fireEvent.change(screen.getByPlaceholderText('Ex.: Campanha Lendária'), {
      target: { value: 'Meta Local' },
    });
    fireEvent.click(screen.getByRole('button', { name: /Registrar Conquista Manual do Hub/i }));

    expect(await screen.findByText('Meta Local')).toBeInTheDocument();
    expect(screen.getAllByText('Registro Manual do Hub').length).toBeGreaterThan(0);

    // Open Services & Xenia tab and confirm honest diagnostics & capability matrix
    fireEvent.click(screen.getByRole('button', { name: /Serviços & Xenia/i }));
    await waitFor(() => {
      expect(screen.getByText(/Matriz Honesta de Compatibilidade/i)).toBeInTheDocument();
      expect(screen.getByText('Xenia Guide LLE')).toBeInTheDocument();
    });
  });
});

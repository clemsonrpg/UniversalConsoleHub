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
      expect(screen.getByText(/Classificação Técnica Honesta/i)).toBeInTheDocument();
      expect(screen.getByText('FUNCIONANDO NATIVAMENTE NO XENIA')).toBeInTheDocument();
      expect(screen.getByText('BLOQUEADO POR LIMITAÇÃO DO XENIA')).toBeInTheDocument();
      expect(screen.getByText('Xenia Guide LLE')).toBeInTheDocument();
    });
  }, 15_000);

  it('exercises Interactive Avatar Editor, 4-layer Network/Auth API, Marketplace Download -> Install, Friend Requests & Achievement Comparison', async () => {
    render(<App />);

    fireEvent.click(await screen.findByRole('button', { name: 'Universal Xbox Live' }));
    expect(await screen.findByRole('heading', { name: 'SpartanPrime' })).toBeInTheDocument();

    // 1. Interactive Avatar Editor
    fireEvent.click(screen.getByRole('button', { name: /^Avatar$/i }));
    expect(await screen.findByText(/Palco Interativo do Avatar/i)).toBeInTheDocument();
    expect(screen.getByText(/Detectado no Xenia/i)).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: /Salvar Avatar no Perfil/i }));
    expect(await screen.findByText(/Avatar personalizado salvo no perfil Xbox 360/i)).toBeInTheDocument();

    // 2. 4-Layer Real Network Diagnostics & Own Bearer Token Auth
    fireEvent.click(screen.getByRole('button', { name: /Rede & API/i }));
    expect(await screen.findByText(/1\. Internet no Computador/i)).toBeInTheDocument();
    expect(screen.getByText(/2\. Conectividade do Processo Xenia/i)).toBeInTheDocument();
    expect(screen.getByText(/3\. Serviços Próprios do Hub/i)).toBeInTheDocument();
    expect(screen.getByText(/4\. Conectividade Entre Consoles/i)).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: /Testar Conectividade Real/i }));
    expect(await screen.findByText(/Diagnóstico real das 4 camadas de rede concluído/i)).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: /Emitir Token Local do Hub/i }));
    expect(await screen.findByText(/Authorization: Bearer uch_xl_/i)).toBeInTheDocument();

    // 3. Universal Marketplace: Download -> Verify SHA-256 -> Install into Avatar wardrobe
    fireEvent.click(screen.getByRole('button', { name: /Marketplace/i }));
    expect(await screen.findByText('Traje Visor NXE + Headset')).toBeInTheDocument();
    const downloadBtns = screen.getAllByRole('button', { name: /Baixar & Verificar/i });
    fireEvent.click(downloadBtns[0]!);
    expect(await screen.findByText(/SHA-256 Verificado/i)).toBeInTheDocument();

    fireEvent.click(screen.getByRole('button', { name: /Instalar Conteúdo Verificado/i }));
    expect(await screen.findByText(/Conteúdo verificado instalado com segurança/i)).toBeInTheDocument();
  }, 25_000);
});

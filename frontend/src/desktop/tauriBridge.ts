/**
 * Minimal Tauri v2 desktop bridge.
 * Preserves 100% of existing web behavior when running in a standard browser;
 * when running inside Tauri, waits for the local FastAPI backend health check
 * and aligns loopback endpoints before React mounts and triggers API requests.
 */
import { config, setEndpoints } from '../services/client';

export interface DesktopBackendState {
  ready: boolean;
  starting: boolean;
  apiUrl: string;
  networkUrl: string;
  error: string | null;
}

export function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

function applyEndpoints(state: DesktopBackendState): void {
  if (state.apiUrl) {
    setEndpoints(state.apiUrl, config.ollamaUrl);
  }
  if (state.networkUrl && typeof window !== 'undefined') {
    (window as unknown as { __CLARIX_NETWORK_API_BASE__?: string }).__CLARIX_NETWORK_API_BASE__ =
      state.networkUrl;
  }
}

export async function waitForDesktopBackend(timeoutMs = 20000): Promise<DesktopBackendState | null> {
  if (!isTauriRuntime()) return null;

  const { invoke } = await import('@tauri-apps/api/core');
  const { listen } = await import('@tauri-apps/api/event');

  // Keep endpoints updated if backend status changes later
  void listen<DesktopBackendState>('clarix://backend-status', (ev) => {
    if (ev.payload) {
      applyEndpoints(ev.payload);
      if (ev.payload.error && !ev.payload.starting) {
        console.error('[Clarix Desktop] Backend status error:', ev.payload.error);
      }
    }
  });

  const deadline = Date.now() + timeoutMs;
  let state = await invoke<DesktopBackendState>('get_backend_state');
  applyEndpoints(state);

  while (!state.ready && !state.error && Date.now() < deadline) {
    await new Promise((r) => setTimeout(r, 150));
    state = await invoke<DesktopBackendState>('get_backend_state');
    applyEndpoints(state);
  }

  return state;
}

export async function retryDesktopBackend(): Promise<DesktopBackendState | null> {
  if (!isTauriRuntime()) return null;
  const { invoke } = await import('@tauri-apps/api/core');
  await invoke<DesktopBackendState>('retry_backend_start');
  return waitForDesktopBackend();
}

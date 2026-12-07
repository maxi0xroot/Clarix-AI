import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
// Self-hosted fonts (no Google Fonts request: required for an air-gapped host).
import '@fontsource/sofia-sans/300.css';
import '@fontsource/sofia-sans/400.css';
import '@fontsource/sofia-sans/600.css';
import '@fontsource/jetbrains-mono/400.css';
import '@fontsource/jetbrains-mono/500.css';
import '@fontsource/jetbrains-mono/700.css';
import '@fontsource/jetbrains-mono/800.css';
import './styles/tokens.css';
import './styles/global.css';
import './styles/ds.css';
import './styles/pages.css';
import App from './App';
import { isTauriRuntime, retryDesktopBackend, waitForDesktopBackend } from './desktop/tauriBridge';

const root = document.getElementById('root');
if (!root) throw new Error('Root element #root not found');

async function bootstrap() {
  if (isTauriRuntime()) {
    try {
      const st = await waitForDesktopBackend();
      if (st && st.error && !st.ready) {
        createRoot(root!).render(
          <div style={{ minHeight: '100vh', display: 'grid', placeItems: 'center', fontFamily: 'system-ui, sans-serif', background: '#e8f2f9', color: '#0f172a', padding: '24px' }}>
            <div style={{ maxWidth: 520, background: '#fff', border: '1px solid #cbd5e1', borderRadius: 14, padding: '24px 28px', boxShadow: '0 8px 30px rgba(15,23,42,0.08)' }}>
              <h2 style={{ margin: '0 0 8px', fontSize: 18 }}>Clarix AI Backend Failed to Start</h2>
              <p style={{ margin: '0 0 16px', fontSize: 13.5, color: '#475569', lineHeight: 1.5 }}>{st.error}</p>
              <button
                type="button"
                onClick={() => { void retryDesktopBackend().then((n) => { if (n?.ready) window.location.reload(); }); }}
                style={{ padding: '9px 18px', borderRadius: 8, border: 0, background: '#1a73e8', color: '#fff', fontWeight: 600, cursor: 'pointer' }}
              >
                Retry Backend Startup
              </button>
            </div>
          </div>
        );
        return;
      }
    } catch (err) {
      console.error('[Clarix Desktop] Failed waiting for backend:', err);
    }
  }
  createRoot(root!).render(<StrictMode><App /></StrictMode>);
}

void bootstrap();

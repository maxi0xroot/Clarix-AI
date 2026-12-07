import { Bell, Menu } from 'lucide-react';
import { NavLink } from 'react-router-dom';
import { useConsole } from '../../state/ConsoleContext';
import styles from './Layout.module.css';

export function TopBar() {
  const { settings, counts, drawerOpen, setDrawerOpen } = useConsole();
  const alerts = counts.pendingApprovals;

  return (
    <header className={styles.top}>
      <div style={{ display: 'inline-flex', alignItems: 'center', gap: '10px', flexWrap: 'wrap' }}>
        <button
          type="button"
          className={styles.mobileMenuBtn}
          onClick={() => setDrawerOpen(!drawerOpen)}
          aria-label={drawerOpen ? 'Close navigation drawer' : 'Open navigation drawer'}
        >
          <Menu width={18} height={18} />
        </button>

        {settings.notifications && alerts > 0 && (
          <NavLink to="/approvals" className={styles.bell} aria-label={`${alerts} approval${alerts > 1 ? 's' : ''} waiting`}>
            <Bell width={14} height={14} />{alerts} approval{alerts > 1 ? 's' : ''} waiting
          </NavLink>
        )}
      </div>
    </header>
  );
}

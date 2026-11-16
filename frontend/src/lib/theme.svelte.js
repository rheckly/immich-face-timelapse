/**
 * Light or dark for the guided view, shared by the header logo and the
 * profile menu. index.html sets data-theme on <html> before the page renders;
 * without an own choice the system setting counts (like Mosaik).
 */
import { STORAGE_KEYS } from './constants.js';

function savedChoice() {
  try {
    const v = localStorage.getItem(STORAGE_KEYS.theme);
    return v === 'light' || v === 'dark' ? v : null;
  } catch {
    return null;
  }
}

/** choice: 'light' | 'dark' | null (system); dark: what is shown now. */
export const theme = $state({
  choice: savedChoice(),
  dark: document.documentElement.dataset.theme !== 'light',
});

export function setTheme(value) {
  theme.choice = value;
  theme.dark = value === 'dark';
  document.documentElement.dataset.theme = value;
  try {
    localStorage.setItem(STORAGE_KEYS.theme, value);
  } catch {
    // The choice just isn't remembered
  }
}

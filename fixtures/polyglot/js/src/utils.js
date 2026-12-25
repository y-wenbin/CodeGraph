export function formatCurrency(cents) {
  return `$${(cents / 100).toFixed(2)}`;
}

export class Logger {
  info(msg) {
    return `[INFO] ${msg}`;
  }
}

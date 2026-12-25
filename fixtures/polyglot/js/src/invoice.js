import { formatCurrency, Logger } from "./utils.js";

export class InvoiceBuilder {
  constructor() {
    this.logger = new Logger();
  }

  renderInvoice(cents) {
    const formatted = formatCurrency(cents);
    this.logger.info(formatted);
    return formatted;
  }
}

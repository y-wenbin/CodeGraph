import { InvoiceBuilder } from "../src/invoice.js";

export function testInvoiceRender() {
  const builder = new InvoiceBuilder();
  return builder.renderInvoice(1999);
}

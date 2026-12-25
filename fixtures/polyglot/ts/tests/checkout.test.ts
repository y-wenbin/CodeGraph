import { CheckoutService, validateOrder } from "../src/checkout";

export function testCheckoutFlow() {
  const svc = new CheckoutService();
  const ok = validateOrder({ id: "ord-1", totalCents: 2500 });
  return ok && svc.processOrder({ id: "ord-1", totalCents: 2500 });
}

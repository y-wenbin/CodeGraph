import { Order, PaymentGateway, StripeGateway } from "./models";

export class CheckoutService {
  private gateway: PaymentGateway;

  constructor(gateway: PaymentGateway = new StripeGateway()) {
    this.gateway = gateway;
  }

  /** Processes an order and charges the configured payment gateway. */
  async processOrder(order: Order): Promise<boolean> {
    const valid = validateOrder(order);
    if (!valid) return false;
    return this.gateway.charge(order.totalCents);
  }
}

export function validateOrder(order: Order): boolean {
  return order.id.length > 0 && order.totalCents > 0;
}

export function registerRoutes(app: any, svc: CheckoutService) {
  app.post("/api/checkout", async (req: any) => {
    return svc.processOrder(req.body);
  });
}

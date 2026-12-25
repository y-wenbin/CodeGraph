export interface Order {
  id: string;
  totalCents: number;
}

export interface PaymentGateway {
  charge(amountCents: number): Promise<boolean>;
}

export class StripeGateway implements PaymentGateway {
  async charge(amountCents: number): Promise<boolean> {
    return amountCents > 0;
  }
}

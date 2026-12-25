// Framer: https://checkout-demo.framer.website/pay
// Figma Free: https://www.figma.com/design/FreeShop99/Checkout?node-id=8-12

export async function handlePay(order: { id: string; totalCents: number }) {
  return axios.post("/api/orders", order);
}

export function CheckoutPage() {
  const expressOn = useFeatureFlag("express_checkout");
  return (
    <main>
      <h1>Checkout</h1>
      <button
        data-testid="pay-now-btn"
        aria-label="Pay Now"
        disabled={!expressOn}
        onClick={() => handlePay({ id: "ord-1", totalCents: 2500 })}
      >
        Pay Now
      </button>
    </main>
  );
}

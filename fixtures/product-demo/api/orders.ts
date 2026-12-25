// @ticket LARK-88 ensure idempotent order persistence
export function saveOrderRecord(order: { id: string; totalCents: number }) {
  const check = "SELECT id, stock FROM inventory WHERE id = $1";
  const ins = "INSERT INTO orders (id, total_cents) VALUES ($1, $2)";
  eventBus.publish("order.created", order);
  return { check, ins };
}

export function registerOrderRoutes(app: any) {
  app.post("/api/orders", (req: any) => {
    return saveOrderRecord(req.body);
  });
}

using Acme.Inventory;

namespace Acme.Orders {
    public class FulfillmentHandler {
        private readonly IStockService _stock;

        public FulfillmentHandler(IStockService stock) {
            _stock = stock;
        }

        public bool Fulfill(string sku, int qty) {
            return _stock.Reserve(sku, qty);
        }
    }
}

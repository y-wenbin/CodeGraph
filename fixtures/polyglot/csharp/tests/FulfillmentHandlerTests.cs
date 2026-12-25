using Acme.Inventory;
using Acme.Orders;

namespace Acme.Tests {
    public class FulfillmentHandlerTests {
        public void TestFulfill() {
            var svc = new WarehouseStockService();
            var handler = new FulfillmentHandler(svc);
            handler.Fulfill("SKU-1", 2);
        }
    }
}

namespace Acme.Inventory {
    public interface IStockService {
        bool Reserve(string sku, int qty);
    }

    public class WarehouseStockService : IStockService {
        public bool Reserve(string sku, int qty) {
            return qty > 0 && !string.IsNullOrEmpty(sku);
        }
    }
}

package store

type Cache interface {
	Get(key string) (string, bool)
}

type MemoryCache struct {
	data map[string]string
}

func (m *MemoryCache) Get(key string) (string, bool) {
	v, ok := m.data[key]
	return v, ok
}

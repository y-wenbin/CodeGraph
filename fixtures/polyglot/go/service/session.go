package service

import "example.com/demo/store"

func LookupSession(c *store.MemoryCache, token string) (string, bool) {
	return c.Get(token)
}

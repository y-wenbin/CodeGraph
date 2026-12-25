package service

import (
	"testing"
	"example.com/demo/store"
)

func TestLookupSession(t *testing.T) {
	c := &store.MemoryCache{}
	_, _ = LookupSession(c, "abc")
}

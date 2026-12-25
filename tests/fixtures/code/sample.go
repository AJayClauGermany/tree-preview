package main

import (
	"fmt"
	io "os"
)

const Version = "1.0"

const (
	A = iota
	B
)

var (
	debug bool = false
)

type Server struct {
	Addr string
	port int
}

type Handler interface {
	Serve(w Writer, r *Request) error
	fmt.Stringer
}

type (
	ID   int
	Pair [2]int
)

type Alias = Server

func New(addr string) *Server {
	return &Server{Addr: addr}
}

func (s *Server) Run(ctx Context) (err error) {
	fmt.Println(s.Addr)
	return nil
}

func Map[T any, U any](xs []T, f func(T) U) []U { return nil }

{ pkgs ? import <nixpkgs> { }, lib, ... }:
let
  version = "1.0";
  mkApp = name: args: pkgs.hello;
in
{
  packages.default = mkApp "x" { };
  overlay = final: prev: { };
  meta = {
    description = "x";
  };
}

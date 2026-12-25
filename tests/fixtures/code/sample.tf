terraform {
  required_version = ">= 1.0"
}

variable "region" {
  type    = string
  default = "eu"
}

locals {
  name = "x"
}

resource "aws_instance" "web" {
  ami = var.region

  ebs_block_device {
    size = 10
  }
}

const fs = require("fs");
import React from "react";

function* gen(limit) {
  yield limit;
}

class Widget extends React.Component {
  static count = 0;
  #secret = 1;
  get size() {
    return 1;
  }
  static create(opts = {}) {
    return new Widget(opts);
  }
}

const render = async ({ name, age }) => {
  console.log(name, age);
};

Widget.prototype.draw = function (ctx) {
  ctx.fill();
};

module.exports = { render };
export default (x) => x * 2;

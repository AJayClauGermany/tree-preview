// SPDX-License-Identifier: MIT
pragma solidity ^0.8.0;

import "./Base.sol";

error Unauthorized(address caller);

uint256 constant LIMIT = 3;

interface IToken {
    function total() external view returns (uint256);
}

library Math {
    function add(uint a, uint b) internal pure returns (uint) { return a + b; }
}

/// A token.
contract Token is Base, IToken {
    using Math for uint;

    struct Holder { address who; uint amount; }
    enum State { Open, Closed }

    mapping(address => uint) public balances;
    event Sent(address indexed to, uint amount);

    modifier onlyOwner() {
        _;
    }

    constructor(uint supply) Base(supply) {
        balances[msg.sender] = supply;
    }

    function send(address to, uint amount) public onlyOwner returns (bool ok) {
        emit Sent(to, amount);
        return true;
    }

    receive() external payable {}
}

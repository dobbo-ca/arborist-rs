// SPDX-License-Identifier: MIT
pragma solidity ^0.8.20;

import {Ownable} from "@openzeppelin/contracts/access/Ownable.sol";
import "./IVault.sol" as Vaults;

interface IToken {
    function transfer(address to, uint256 amount) external returns (bool);
}

library Math {
    function max(uint256 a, uint256 b) internal pure returns (uint256) {
        return a > b ? a : b;
    }
}

contract Vault is Ownable, IToken {
    using Math for uint256;

    event Deposited(address indexed who, uint256 amount);
    error Insufficient(uint256 have, uint256 want);

    mapping(address => uint256) public balances;

    modifier nonZero(uint256 amount) {
        require(amount > 0, "zero");
        _;
    }

    constructor() Ownable(msg.sender) {}

    function deposit() external payable nonZero(msg.value) {
        balances[msg.sender] += msg.value;
        emit Deposited(msg.sender, msg.value);
    }

    function transfer(address to, uint256 amount) external returns (bool) {
        if (balances[msg.sender] < amount) revert Insufficient(balances[msg.sender], amount);
        balances[msg.sender] -= amount;
        balances[to] += amount;
        return true;
    }
}

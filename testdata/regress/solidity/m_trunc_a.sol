pragma solidity >=0.7.0 <0.9.0;
pragma abicoder v2;

import * as All from "./all.sol";

type Price is uint128;

struct Point { int256 x; int256 y; }

enum State { Idle, Running, Done }

uint256 constant LIMIT = 1_000_000;

function free(uint[] memory a) pure returns (uint s) {
    for (uint i = 0; i < a.length; ++i) s += a[i];
}

abstract contract Base {
    State internal state;
    uint256 public immutable start;
    bytes32 private constant H = kecca
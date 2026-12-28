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
    bytes32 private constant H = keccak256("h");

    constructor(uint256 s) { start = s; }

    function f() public virtual returns (uint256);

    receive() external payable {}
    fallback(bytes calldata d) external returns (bytes memory) { return d; }
}

contract C is Base(1) {
    Point[] public points;
    function(uint) external returns (uint) callback;

    function f() public override returns (uint256 r) {
        unchecked { r = 2 ** 8 + 0xff - 1e3; }
        while (r > 10) { r /= 2; }
        do { r++; } while (r < 5);
        (uint a, , uint b) = (1, 2, 3);
        Point memory p = Point({x: int256(a), y: -1});
        points.push(p);
        delete points[0];
        try this.g{value: 1 ether, gas: 5000}(b) returns (uint v) {
            r = v;
        } catch Error(string memory reason) {
            revert(reason);
        } catch (bytes memory) {
            return 0;
        }
        assembly {
            let x := add(r,
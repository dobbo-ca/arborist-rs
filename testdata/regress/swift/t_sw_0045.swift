
public static func & (lhs: Self, rhs: some SQLExpressible) -> SQLExpression {
    .associativeBinary(.bitwiseAnd, [lhs.sqlExpression, rhs.sqlExpression])
}

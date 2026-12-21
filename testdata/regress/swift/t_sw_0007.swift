class Computer<T> {
    @available(*, deprecated, message: "See replacement: computeV2")
    func compute() { }

    @available(*, deprecated, message: "See replacement: computeV2")
    var computeResult: T!

    @available(swift 3.0.2)
    @available(iOS 10.0, macOS 10.12, *)
    func computeV2() { }
}

enum ComputeType {
    case v2

    @available(*, deprecated, message: "See replacement: computeV2`")
    case v1
}

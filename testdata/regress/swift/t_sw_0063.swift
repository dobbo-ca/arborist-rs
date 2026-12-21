
func doSomething() async throws {
    if let a = try await Foo.getValue() {
        return a
    }
    guard let b = try await Foo.getValue() else {
        return defaultValue
    }
    return b
}

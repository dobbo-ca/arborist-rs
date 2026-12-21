
private actor CounterActor {
    private var count = 0

    func next() -> Int {
        count += 1
        return count
    }

    nonisolated func eventuallyIncrement() {
        Task {
            await next()
        }
    }
}

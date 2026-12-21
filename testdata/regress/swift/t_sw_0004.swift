
class Something {
    let u: Int = 4
    var v: Int?
    lazy var w: Int = x
    var x: Int { w }
    var y: Int {
        get { v }
        set(newValue) { }
    }
    var z: Int {
        get { v }
        set { return v = newValue }
    }
}

class SomethingElse: ThingProvider {
    var thing: String {
        guard let thing = optionalThing else {
            fatalError()
        }
        return thing
    }

    class override func nothing() { }
}

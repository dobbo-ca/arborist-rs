
@objc(Test)
class Test : Protocol {
    @objc(someArgument:)
    dynamic func someFunction(with argument: Int) { }

    @DocumentationAnnotation(help: "Calls this function nicely.")
    func someFunction(nice argument: Int) { }
}

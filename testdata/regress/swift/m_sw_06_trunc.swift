import Foundation
import UIKit

protocol Processor {
    func process() -> [String]
}

protocol Loggable {
    func log()
}

class BaseProcessor {}

class Result<T> {}

class DataProcessor: BaseProcessor, Processor {
    private var items: [String] = []
    var current: Result<DataProcessor> = Result<DataProcessor>()

    init() {}

    deinit {}

    func addItem(_ item: String) {
        items.append(item)
    }

    func process() -
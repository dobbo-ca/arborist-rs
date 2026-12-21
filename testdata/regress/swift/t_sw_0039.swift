
func answerToTheUltimateQuestionOfLifeTheUniverseAndEverything() -> Int { return 42 }
func getConfig() -> [String: Int] {
    return [
        "TimeoutMillis": 1000,
        "RetryCount": 5,
        "RetryBackoffMillis": 5000
    ]
}

func returnGetsImplicitlyUnwrapped() -> String! {
    return nil
}

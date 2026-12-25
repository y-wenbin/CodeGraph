source("R/pipeline.R")

test_run_pipeline <- function() {
  res <- run_pipeline(c(1, 2, 3))
  stopifnot(res > 0)
}

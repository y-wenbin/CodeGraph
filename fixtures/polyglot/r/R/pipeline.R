source("R/stats.R")

run_pipeline <- function(raw_values) {
  normed <- normalize_vector(raw_values)
  compute_mean(normed)
}

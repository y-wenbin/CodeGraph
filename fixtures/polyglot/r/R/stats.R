normalize_vector <- function(values) {
  total <- sum(values)
  if (total == 0) {
    return(values)
  }
  values / total
}

compute_mean <- function(values) {
  mean(values)
}

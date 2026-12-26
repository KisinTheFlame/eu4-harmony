local france = { country = "FRA" }
return {
  effects = {
    qa_peer_digit = function(game, digit)
      local prior = game.script.variable(france, "qa_sequence").value
      game.script.set_variable(france, "qa_sequence", prior * 10 + digit)
    end,
  },
}

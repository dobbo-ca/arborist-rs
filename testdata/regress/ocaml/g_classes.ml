let log s = print_string s

class counter = object
  val mutable count = 0
  method get = count
  method incr = count <- count + 1
end

class widget = object
  method render = log "rendered"
end
module Alpha = struct
  let f x = x
end
and Beta = struct
  let g x = x
end
class alpha = object
  method m = 1
end
and beta = object
  method n = 2
end

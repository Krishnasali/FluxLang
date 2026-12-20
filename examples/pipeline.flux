// Pipe an expression through unary functions.
fn double(x) = x * 2;
fn square(x) = x * x;

print 5 |> double |> square;

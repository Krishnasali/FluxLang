fn sales(day) = 80 + day * 12;
fn after_discount(price) = if price >= 120 { price * 9 / 10 } else { price };

let day = 1;
let total = 0;
while day <= 5 {
    let net = day |> sales |> after_discount;
    total = total + net;
    day = day + 1;
}
print total;

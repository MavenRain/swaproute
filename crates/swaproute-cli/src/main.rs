#![allow(clippy::needless_for_each)]

fn main() {
    let pools = swaproute_mock::pools();
    println!("=== swaproute demo ===\n");

    // Show available tokens
    println!("Tokens:");
    swaproute_mock::tokens().iter().for_each(|t| {
        println!("  {} ({})", swaproute_mock::token_label(*t), t);
    });

    // Show pools
    println!("\nPools:");
    pools.iter().for_each(|p| {
        println!(
            "  {}: {}/{} -- reserves {} / {}",
            p.id(),
            swaproute_mock::token_label(p.token_a()),
            swaproute_mock::token_label(p.token_b()),
            p.reserve_a(),
            p.reserve_b(),
        );
    });

    // Build routing graph
    let graph = swaproute_router::PoolGraph::build(pools);

    // Demo swap: 100 LINK -> DAI (multi-hop required)
    let token_in = swaproute_mock::link();
    let token_out = swaproute_mock::dai();
    let amount_in = swaproute_domain::Amount::new(100_000_000); // 100 LINK
    let max_hops = swaproute_domain::HopCount::new(4);

    println!(
        "\n--- Quote: {} {} -> {} ---\n",
        amount_in,
        swaproute_mock::token_label(token_in),
        swaproute_mock::token_label(token_out),
    );

    print_quote_result(
        swaproute_router::find_best_quote(&graph, token_in, token_out, amount_in, max_hops),
        token_out,
    );

    // Demo swap: 1 WETH -> USDC (direct)
    let token_in_2 = swaproute_mock::weth();
    let token_out_2 = swaproute_mock::usdc();
    let amount_in_2 = swaproute_domain::Amount::new(1_000_000); // 1 WETH

    println!(
        "\n--- Quote: {} {} -> {} ---\n",
        amount_in_2,
        swaproute_mock::token_label(token_in_2),
        swaproute_mock::token_label(token_out_2),
    );

    print_quote_result(
        swaproute_router::find_best_quote(&graph, token_in_2, token_out_2, amount_in_2, max_hops),
        token_out_2,
    );
}

fn print_quote_result(
    result: Result<swaproute_domain::Quote, swaproute_router::RouterError>,
    token_out: swaproute_domain::TokenId,
) {
    result.map_or_else(
        |err| println!("Error: {err}"),
        |quote| {
            println!("Output:       {} {}", quote.swap().amount_out(), swaproute_mock::token_label(token_out));
            println!("Price impact: {}", quote.swap().price_impact());
            println!("Gas estimate: {}", quote.gas_estimate());
            println!("Status:       {:?}", quote.status());
            println!("\nRoute:");
            print_route_kind(quote.route());
        },
    );
}

fn print_route_kind(route_kind: &swaproute_domain::RouteKind) {
    match route_kind {
        swaproute_domain::RouteKind::Single(route) => {
            println!("  Single path:");
            print_hops(route.hops(), "    ");
        }
        swaproute_domain::RouteKind::Split(legs) => {
            println!("  Split route:");
            legs.iter().for_each(|leg| {
                println!("    Leg ({}):", leg.weight());
                print_hops(leg.route().hops(), "      ");
            });
        }
    }
}

fn print_hops(hops: &[swaproute_domain::route::Hop], indent: &str) {
    hops.iter().for_each(|hop| {
        println!(
            "{}{} -> {} via {}",
            indent,
            swaproute_mock::token_label(hop.token_in()),
            swaproute_mock::token_label(hop.token_out()),
            hop.pool_id(),
        );
    });
}

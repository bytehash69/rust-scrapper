use clap::{Parser, Subcommand};
use reqwest::Client;
use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use std::io::Write;

#[derive(Parser)]
#[command(name = "webscraper")]
#[command(about = "A CLI tool for scraping e-commerce websites", long_about = None)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    Scrape {
        #[arg(
            short,
            long,
            default_value = "https://www.scrapingcourse.com/ecommerce/"
        )]
        url: String,

        #[arg(short, long)]
        details: bool,

        #[arg(short, long, default_value = "console")]
        format: String,

        #[arg(short, long)]
        output: Option<String>,

        #[arg(short, long)]
        limit: Option<usize>,
    },

    Product {
        url: String,

        #[arg(short, long, default_value = "console")]
        format: String,
    },
}

#[derive(Debug, Serialize, Deserialize)]
struct Product {
    name: String,
    price: String,
    url: String,
    image_url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    details: Option<ProductDetails>,
}

#[derive(Debug, Serialize, Deserialize)]
struct ProductDetails {
    name: String,
    description: String,
    additional_info: Vec<String>,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();

    match cli.command {
        Commands::Scrape {
            url,
            details,
            format,
            output,
            limit,
        } => {
            scrape_products(url, details, format, output, limit).await?;
        }
        Commands::Product { url, format } => {
            scrape_single_product(url, format).await?;
        }
    }

    Ok(())
}

async fn scrape_products(
    url: String,
    fetch_details: bool,
    format: String,
    output: Option<String>,
    limit: Option<usize>,
) -> Result<(), Box<dyn std::error::Error>> {
    let client = Client::new();

    println!("Scraping products from: {}", url);

    let res = client.get(&url).send().await?;
    let html = res.text().await?;
    let document = Html::parse_document(&html);

    let product_selector = Selector::parse("li.product")?;
    let link_selector = Selector::parse("a")?;
    let img_selector = Selector::parse("img")?;
    let h2_selector = Selector::parse("h2")?;
    let price_selector = Selector::parse(".price")?;

    let mut products: Vec<Product> = Vec::new();
    let html_products = document.select(&product_selector);

    for (index, product_element) in html_products.enumerate() {
        if let Some(max) = limit {
            if index >= max {
                break;
            }
        }

        let product_url = product_element
            .select(&link_selector)
            .next()
            .and_then(|a| a.value().attr("href"))
            .map(str::to_owned);

        let img_url = product_element
            .select(&img_selector)
            .next()
            .and_then(|img| img.value().attr("src"))
            .map(str::to_owned);

        let product_name = product_element
            .select(&h2_selector)
            .next()
            .map(|h2| h2.text().collect::<String>().trim().to_string());

        let product_price = product_element
            .select(&price_selector)
            .next()
            .map(|price| price.text().collect::<String>().trim().to_string());

        if let (Some(name), Some(price), Some(url), Some(image)) =
            (product_name, product_price, product_url, img_url)
        {
            let mut product = Product {
                name: name.clone(),
                price,
                url: url.clone(),
                image_url: image,
                details: None,
            };

            if fetch_details {
                print!("  Fetching details for: {}...", product.name);
                std::io::stdout().flush()?;

                match fetch_product_details(&client, &url).await {
                    Ok(details) => {
                        product.details = Some(details);
                        println!(" ✓");
                    }
                    Err(e) => {
                        println!(" ✗ ({})", e);
                    }
                }
            }

            products.push(product);
        }
    }

    println!("\nFound {} products", products.len());

    match format.as_str() {
        "json" => {
            let json = serde_json::to_string_pretty(&products)?;
            if let Some(path) = output {
                std::fs::write(&path, json)?;
                println!("Saved to: {}", path);
            } else {
                println!("\n{}", json);
            }
        }
        _ => {
            println!("\nProducts:\n");
            for (i, product) in products.iter().enumerate() {
                println!("{}. {}", i + 1, product.name);
                println!("   Price: {}", product.price);
                println!("   URL: {}", product.url);
                if let Some(details) = &product.details {
                    println!("   Description: {}", details.description);
                }
                println!();
            }
        }
    }

    Ok(())
}

async fn scrape_single_product(
    url: String,
    format: String,
) -> Result<(), Box<dyn std::error::Error>> {
    let client = Client::new();

    println!("Scraping product: {}", url);

    let details = fetch_product_details(&client, &url).await?;

    match format.as_str() {
        "json" => {
            let json = serde_json::to_string_pretty(&details)?;
            println!("\n{}", json);
        }
        _ => {
            println!("\n Product Details:\n");
            println!("Name: {}", details.name);
            println!("Description: {}", details.description);
            if !details.additional_info.is_empty() {
                println!("\nAdditional Information:");
                for info in &details.additional_info {
                    println!("  • {}", info);
                }
            }
        }
    }

    Ok(())
}

async fn fetch_product_details(
    client: &Client,
    url: &str,
) -> Result<ProductDetails, Box<dyn std::error::Error>> {
    let res = client.get(url).send().await?;
    let html = res.text().await?;
    let document = Html::parse_document(&html);

    let title_selector = Selector::parse("h1.product_title")?;
    let description_selector = Selector::parse("div.woocommerce-Tabs-panel p")?;
    let info_label_selector = Selector::parse("th.woocommerce-product-attributes-item__label")?;

    let name = document
        .select(&title_selector)
        .next()
        .map(|h1| h1.text().collect::<String>().trim().to_string())
        .unwrap_or_else(|| "Unknown".to_string());

    let description = document
        .select(&description_selector)
        .next()
        .map(|p| {
            p.text()
                .collect::<String>()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        })
        .unwrap_or_else(|| "No description available".to_string());

    let additional_info: Vec<String> = document
        .select(&info_label_selector)
        .map(|label| label.text().collect::<String>().trim().to_string())
        .collect();

    Ok(ProductDetails {
        name,
        description,
        additional_info,
    })
}

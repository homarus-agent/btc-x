//! HTTP API for creating unsigned Bitcoin transactions.

use actix_web::{web, App, HttpResponse, HttpServer, Responder};
use btcx_lib::{create_unsigned_response, CreateTxRequest, Network};

/// Handler for the `/create-tx` endpoint.
async fn create_tx(
    network: web::Data<Network>,
    request: web::Json<CreateTxRequest>,
) -> impl Responder {
    match create_unsigned_response(&request, **network) {
        Ok(response) => HttpResponse::Ok().json(response),
        Err(e) => HttpResponse::BadRequest().body(e.to_string()),
    }
}

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    let network = web::Data::new(Network::Bitcoin);

    HttpServer::new(move || {
        App::new()
            .app_data(network.clone())
            .route("/create-tx", web::post().to(create_tx))
    })
    .bind("0.0.0.0:8081")?
    .run()
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use actix_web::test;
    use btcx_lib::{CreateTxOutput, CreateTxUtxo};
    use btcx_lib::CoinSelectionStrategy;

    const ADDRESS: &str = "1A1zP1eP5QGefi2DMPTfTL5SLmv7DivfNa";
    const SCRIPT_PUBKEY: &str = "76a91462e907b15cbf27d5425399ebf6f0fb50ebb88f1888ac";

    fn request() -> CreateTxRequest {
        CreateTxRequest {
            utxos: vec![CreateTxUtxo {
                txid: "3832f861eb0fd967fd079da2ee90e415d295dbc81bfb895b73a220aa689c89eb"
                    .into(),
                vout: 0,
                amount: 100_000,
                script_pubkey: Some(SCRIPT_PUBKEY.into()),
                address: Some(ADDRESS.into()),
            }],
            outputs: vec![CreateTxOutput {
                address: ADDRESS.into(),
                amount: 50_000,
            }],
            change_address: Some(ADDRESS.into()),
            fee_rate: 10.0,
            coin_selection: CoinSelectionStrategy::LargestFirst,
            shuffle_inputs: false,
            shuffle_outputs: false,
            ..Default::default()
        }
    }

    #[actix_web::test]
    async fn create_tx_returns_unsigned_transaction() {
        let app = test::init_service(
            App::new()
                .app_data(web::Data::new(Network::Bitcoin))
                .route("/create-tx", web::post().to(create_tx)),
        )
        .await;
        let req = test::TestRequest::post()
            .uri("/create-tx")
            .set_json(request())
            .to_request();

        let resp = test::call_service(&app, req).await;

        assert!(resp.status().is_success());
        let body: btcx_lib::CreateTxResponse = test::read_body_json(resp).await;
        assert!(body.tx_hex.starts_with("02000000"));
        assert_eq!(body.fee, 2_260);
        assert_eq!(body.change, 47_740);
    }

    #[actix_web::test]
    async fn old_route_is_gone() {
        let app = test::init_service(
            App::new()
                .app_data(web::Data::new(Network::Bitcoin))
                .route("/create-tx", web::post().to(create_tx)),
        )
        .await;
        let req = test::TestRequest::post()
            .uri("/create_tx")
            .set_json(request())
            .to_request();

        let resp = test::call_service(&app, req).await;

        assert_eq!(resp.status(), actix_web::http::StatusCode::NOT_FOUND);
    }

    #[actix_web::test]
    async fn invalid_address_returns_bad_request() {
        let app = test::init_service(
            App::new()
                .app_data(web::Data::new(Network::Bitcoin))
                .route("/create-tx", web::post().to(create_tx)),
        )
        .await;
        let mut request = request();
        request.outputs[0].address = "not-an-address".into();
        let req = test::TestRequest::post()
            .uri("/create-tx")
            .set_json(request)
            .to_request();

        let resp = test::call_service(&app, req).await;

        assert_eq!(resp.status(), actix_web::http::StatusCode::BAD_REQUEST);
    }

    #[actix_web::test]
    async fn insufficient_funds_returns_bad_request() {
        let app = test::init_service(
            App::new()
                .app_data(web::Data::new(Network::Bitcoin))
                .route("/create-tx", web::post().to(create_tx)),
        )
        .await;
        let mut request = request();
        request.outputs[0].amount = 100_000;
        let req = test::TestRequest::post()
            .uri("/create-tx")
            .set_json(request)
            .to_request();

        let resp = test::call_service(&app, req).await;

        assert_eq!(resp.status(), actix_web::http::StatusCode::BAD_REQUEST);
    }
}

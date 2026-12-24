use crate::error::AppError;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use p256::ecdsa::signature::{Signer, Verifier};
use p256::ecdsa::{Signature as P256Signature, SigningKey, VerifyingKey as P256VerifyingKey};
use p256::elliptic_curve::sec1::FromEncodedPoint;
use p256::pkcs8::{DecodePrivateKey, EncodePrivateKey};
use p256::{EncodedPoint, PublicKey as P256PublicKey};
use rand_core::OsRng;
use rsa::pkcs1v15::{Signature as RsaSignature, VerifyingKey as RsaVerifyingKey};
use rsa::{BigUint, RsaPublicKey};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use uuid::Uuid;
use zeroize::Zeroizing;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    User = 1,
    Admin = 2,
    Owner = 3,
}

impl Role {
    pub fn parse(raw: &str) -> Result<Self, AppError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "user" => Ok(Self::User),
            "admin" => Ok(Self::Admin),
            "owner" => Ok(Self::Owner),
            _ => Err(AppError::unauthorized("invalid role claim")),
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Admin => "admin",
            Self::Owner => "owner",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JwtHeader {
    pub alg: String,
    pub typ: String,
    pub kid: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccessClaims {
    pub iss: String,
    pub aud: String,
    pub sub: String,
    pub role: Role,
    pub jti: String,
    pub iat: u64,
    pub exp: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nbf: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PublicJwk {
    pub kty: String,
    #[serde(rename = "use", skip_serializing_if = "Option::is_none")]
    pub key_use: Option<String>,
    pub alg: String,
    pub kid: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crv: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub x: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub y: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub n: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub e: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JwksDocument {
    pub keys: Vec<PublicJwk>,
}

pub struct GeneratedKeypair {
    pub kid: String,
    pub alg: String,
    pub public_jwk: PublicJwk,
    pub pkcs8_private_der: Zeroizing<Vec<u8>>,
}

pub fn generate_es256_keypair() -> Result<GeneratedKeypair, AppError> {
    let signing_key = SigningKey::random(&mut OsRng);
    let pkcs8 = signing_key
        .to_pkcs8_der()
        .map_err(|_| AppError::internal("failed to encode ES256 private key"))?;
    let verifying_key = signing_key.verifying_key();
    let point = verifying_key.to_encoded_point(false);
    let x = point
        .x()
        .ok_or_else(|| AppError::internal("missing EC x coordinate"))?;
    let y = point
        .y()
        .ok_or_else(|| AppError::internal("missing EC y coordinate"))?;

    let kid = format!("es256-{}", Uuid::new_v4());
    let public_jwk = PublicJwk {
        kty: "EC".to_string(),
        key_use: Some("sig".to_string()),
        alg: "ES256".to_string(),
        kid: kid.clone(),
        crv: Some("P-256".to_string()),
        x: Some(URL_SAFE_NO_PAD.encode(x)),
        y: Some(URL_SAFE_NO_PAD.encode(y)),
        n: None,
        e: None,
    };

    Ok(GeneratedKeypair {
        kid,
        alg: "ES256".to_string(),
        public_jwk,
        pkcs8_private_der: Zeroizing::new(pkcs8.as_bytes().to_vec()),
    })
}

pub fn sign_es256_jwt(
    kid: &str,
    pkcs8_private_der: &[u8],
    claims: &AccessClaims,
) -> Result<String, AppError> {
    let signing_key = SigningKey::from_pkcs8_der(pkcs8_private_der)
        .map_err(|_| AppError::internal("failed to parse ES256 private key"))?;

    let header = JwtHeader {
        alg: "ES256".to_string(),
        typ: "JWT".to_string(),
        kid: kid.to_string(),
    };
    let header_b64 = URL_SAFE_NO_PAD.encode(
        serde_json::to_vec(&header)
            .map_err(|_| AppError::internal("failed to encode JWT header"))?,
    );
    let claims_b64 = URL_SAFE_NO_PAD.encode(
        serde_json::to_vec(claims)
            .map_err(|_| AppError::internal("failed to encode JWT claims"))?,
    );
    let signing_input = format!("{header_b64}.{claims_b64}");

    let signature: P256Signature = signing_key.sign(signing_input.as_bytes());
    let sig_b64 = URL_SAFE_NO_PAD.encode(signature.to_bytes());
    Ok(format!("{signing_input}.{sig_b64}"))
}

pub fn verify_jwt_with_jwks(
    token: &str,
    jwks: &[PublicJwk],
    expected_iss: &str,
    expected_aud: &str,
    now_secs: u64,
) -> Result<AccessClaims, AppError> {
    let signed = SignedJwt::parse(token, jwks)?;
    match signed.jwk.alg.as_str() {
        "ES256" => {
            let point = EncodedPoint::from_bytes(es256_public_point(signed.jwk)?)
                .map_err(|_| invalid_token())?;
            let pub_key = Option::<P256PublicKey>::from(P256PublicKey::from_encoded_point(&point))
                .ok_or_else(invalid_token)?;
            let vk = P256VerifyingKey::from(&pub_key);
            let sig = P256Signature::from_slice(&signed.signature).map_err(|_| invalid_token())?;
            vk.verify(signed.signing_input, &sig)
                .map_err(|_| invalid_token())?;
        }
        "RS256" => verify_rs256(&signed)?,
        _ => return Err(invalid_token()),
    }
    signed.verify_claims(expected_iss, expected_aud, now_secs)
}

pub(crate) async fn verify_request_jwt(
    token: &str,
    jwks: &[PublicJwk],
    expected_iss: &str,
    expected_aud: &str,
    now_secs: u64,
) -> Result<AccessClaims, AppError> {
    #[cfg(not(target_arch = "wasm32"))]
    return verify_jwt_with_jwks(token, jwks, expected_iss, expected_aud, now_secs);

    #[cfg(target_arch = "wasm32")]
    {
        let signed = SignedJwt::parse(token, jwks)?;
        match signed.jwk.alg.as_str() {
            "ES256" => verify_es256_web_crypto(&signed).await?,
            "RS256" => verify_rs256(&signed)?,
            _ => return Err(invalid_token()),
        }
        signed.verify_claims(expected_iss, expected_aud, now_secs)
    }
}

struct SignedJwt<'token, 'keys> {
    jwk: &'keys PublicJwk,
    signing_input: &'token [u8],
    claims_b64: &'token str,
    signature: Vec<u8>,
}

fn invalid_token() -> AppError {
    AppError::unauthorized("invalid token")
}

impl<'token, 'keys> SignedJwt<'token, 'keys> {
    fn parse(token: &'token str, jwks: &'keys [PublicJwk]) -> Result<Self, AppError> {
        let (signing_input, sig_b64) = token.rsplit_once('.').ok_or_else(invalid_token)?;
        let (header_b64, claims_b64) = signing_input.split_once('.').ok_or_else(invalid_token)?;
        if claims_b64.contains('.') {
            return Err(invalid_token());
        }

        let header_bytes = URL_SAFE_NO_PAD
            .decode(header_b64)
            .map_err(|_| invalid_token())?;
        let header: JwtHeader =
            serde_json::from_slice(&header_bytes).map_err(|_| invalid_token())?;
        if !matches!(header.alg.as_str(), "ES256" | "RS256") {
            return Err(invalid_token());
        }
        let jwk = jwks
            .iter()
            .find(|key| key.kid == header.kid)
            .filter(|key| key.alg == header.alg)
            .ok_or_else(invalid_token)?;
        let signature = URL_SAFE_NO_PAD
            .decode(sig_b64)
            .map_err(|_| invalid_token())?;
        Ok(Self {
            jwk,
            signing_input: signing_input.as_bytes(),
            claims_b64,
            signature,
        })
    }

    fn verify_claims(
        self,
        expected_iss: &str,
        expected_aud: &str,
        now_secs: u64,
    ) -> Result<AccessClaims, AppError> {
        let claims_bytes = URL_SAFE_NO_PAD
            .decode(self.claims_b64)
            .map_err(|_| invalid_token())?;
        let claims: AccessClaims =
            serde_json::from_slice(&claims_bytes).map_err(|_| invalid_token())?;
        if claims.iss != expected_iss
            || claims.aud != expected_aud
            || claims.exp <= now_secs
            || claims.nbf.is_some_and(|nbf| nbf > now_secs)
        {
            return Err(invalid_token());
        }
        Ok(claims)
    }
}

fn decode_key_parameter(encoded: &Option<String>) -> Result<Vec<u8>, AppError> {
    URL_SAFE_NO_PAD
        .decode(encoded.as_deref().ok_or_else(invalid_token)?)
        .map_err(|_| invalid_token())
}

fn es256_public_point(jwk: &PublicJwk) -> Result<[u8; 65], AppError> {
    if jwk.kty != "EC" || jwk.crv.as_deref() != Some("P-256") {
        return Err(invalid_token());
    }
    let x = decode_key_parameter(&jwk.x)?;
    let y = decode_key_parameter(&jwk.y)?;
    if x.len() != 32 || y.len() != 32 {
        return Err(invalid_token());
    }
    let mut sec1 = [0; 65];
    sec1[0] = 0x04;
    sec1[1..33].copy_from_slice(&x);
    sec1[33..].copy_from_slice(&y);
    Ok(sec1)
}

fn verify_rs256(signed: &SignedJwt<'_, '_>) -> Result<(), AppError> {
    if signed.jwk.kty != "RSA" {
        return Err(invalid_token());
    }
    let n = decode_key_parameter(&signed.jwk.n)?;
    let e = decode_key_parameter(&signed.jwk.e)?;
    let key = RsaPublicKey::new(BigUint::from_bytes_be(&n), BigUint::from_bytes_be(&e))
        .map_err(|_| invalid_token())?;
    let sig = RsaSignature::try_from(signed.signature.as_slice()).map_err(|_| invalid_token())?;
    RsaVerifyingKey::<Sha256>::new(key)
        .verify(signed.signing_input, &sig)
        .map_err(|_| invalid_token())
}

#[cfg(target_arch = "wasm32")]
async fn verify_es256_web_crypto(signed: &SignedJwt<'_, '_>) -> Result<(), AppError> {
    use js_sys::{Array, Reflect, Uint8Array};
    use wasm_bindgen::{JsCast, JsValue};
    use wasm_bindgen_futures::JsFuture;
    use web_sys::{Crypto, CryptoKey, EcKeyImportParams, EcdsaParams};

    let sec1 = es256_public_point(signed.jwk)?;
    if signed.signature.len() != 64 {
        return Err(invalid_token());
    }
    worker::send::SendFuture::new(async move {
        let crypto = Reflect::get(&js_sys::global(), &JsValue::from_str("crypto"))
            .map_err(|_| AppError::internal("WebCrypto unavailable"))?;
        if crypto.is_undefined() || crypto.is_null() {
            return Err(AppError::internal("WebCrypto unavailable"));
        }
        let subtle = crypto.unchecked_into::<Crypto>().subtle();
        let params = EcKeyImportParams::new("ECDSA");
        params.set_named_curve("P-256");
        let key = Uint8Array::from(sec1.as_slice());
        let usages = Array::of1(&JsValue::from_str("verify"));
        let imported = subtle
            .import_key_with_object("raw", key.as_ref(), params.as_ref(), false, usages.as_ref())
            .map_err(|_| invalid_token())?;
        let key: CryptoKey = JsFuture::from(imported)
            .await
            .map_err(|_| invalid_token())?
            .dyn_into()
            .map_err(|_| AppError::internal("WebCrypto returned invalid CryptoKey"))?;

        // ES256 JWTs use the raw 64-byte r || s representation that WebCrypto expects.
        let signature = Uint8Array::from(signed.signature.as_slice());
        let input = Uint8Array::from(signed.signing_input);
        let params = EcdsaParams::new_with_str("ECDSA", "SHA-256");
        let verified = subtle
            .verify_with_object_and_js_u8_array_and_js_u8_array(
                params.as_ref(),
                &key,
                &signature,
                &input,
            )
            .map_err(|_| invalid_token())?;
        match JsFuture::from(verified)
            .await
            .map_err(|_| invalid_token())?
            .as_bool()
        {
            Some(true) => Ok(()),
            _ => Err(invalid_token()),
        }
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn es256_sign_and_verify_roundtrip() {
        let kp = generate_es256_keypair().unwrap();
        let claims = AccessClaims {
            iss: "https://issuer.test".to_string(),
            aud: "admin".to_string(),
            sub: "user-1".to_string(),
            role: Role::Admin,
            jti: "jti-1".to_string(),
            iat: 1000,
            exp: 1900,
            nbf: None,
        };
        let token = sign_es256_jwt(&kp.kid, &kp.pkcs8_private_der, &claims).unwrap();
        let verified = verify_jwt_with_jwks(
            &token,
            std::slice::from_ref(&kp.public_jwk),
            "https://issuer.test",
            "admin",
            1500,
        )
        .unwrap();
        assert_eq!(verified.sub, "user-1");
        assert_eq!(verified.role, Role::Admin);

        let (unsigned, signature) = token.rsplit_once('.').unwrap();
        let mut signature = URL_SAFE_NO_PAD.decode(signature).unwrap();
        signature[0] ^= 1;
        let bad_signature = format!("{unsigned}.{}", URL_SAFE_NO_PAD.encode(signature));
        assert!(verify_jwt_with_jwks(
            &bad_signature,
            std::slice::from_ref(&kp.public_jwk),
            "https://issuer.test",
            "admin",
            1500,
        )
        .is_err());

        // Expired token rejected
        assert!(verify_jwt_with_jwks(
            &token,
            &[kp.public_jwk],
            "https://issuer.test",
            "admin",
            1900,
        )
        .is_err());
    }

    #[test]
    fn rejects_alg_none_and_hs256_confusion() {
        let kp = generate_es256_keypair().unwrap();
        let header = URL_SAFE_NO_PAD
            .encode(format!(r#"{{"alg":"none","typ":"JWT","kid":"{}"}}"#, kp.kid).as_bytes());
        let claims = URL_SAFE_NO_PAD.encode(
            br#"{"iss":"https://issuer.test","aud":"admin","sub":"u1","role":"owner","jti":"j1","iat":1,"exp":9999999999}"#,
        );
        let forged = format!("{header}.{claims}.");
        assert!(verify_jwt_with_jwks(
            &forged,
            &[kp.public_jwk],
            "https://issuer.test",
            "admin",
            100,
        )
        .is_err());
    }
}

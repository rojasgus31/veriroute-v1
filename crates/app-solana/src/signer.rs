use ed25519_dalek::{Keypair, PublicKey, Signature, Signer, SecretKey};
use rand::SeedableRng;

pub struct AuthoritySigner {
    secret_bytes: [u8; 32],
    public: PublicKey,
}

impl Default for AuthoritySigner {
    fn default() -> Self {
        let mut csprng = rand::rngs::StdRng::from_entropy();
        let kp: Keypair = Keypair::generate(&mut csprng);
        Self {
            secret_bytes: kp.secret.to_bytes(),
            public: kp.public,
        }
    }
}

impl AuthoritySigner {
    pub fn pubkey(&self) -> PublicKey {
        self.public
    }

    pub fn sign_message(&self, message: &[u8]) -> Signature {
        let secret = SecretKey::from_bytes(&self.secret_bytes).unwrap();
        let kp = Keypair {
            secret,
            public: self.public,
        };
        kp.sign(message)
    }
}

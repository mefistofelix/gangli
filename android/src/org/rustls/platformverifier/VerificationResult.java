package org.rustls.platformverifier;

/** What {@link CertificateVerifier} answers; the Rust side reads these two fields by name. */
public final class VerificationResult {
    public final int code;
    public final String message;

    VerificationResult(int code, String message) {
        this.code = code;
        this.message = message;
    }
}

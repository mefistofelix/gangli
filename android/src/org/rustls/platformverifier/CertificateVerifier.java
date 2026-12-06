package org.rustls.platformverifier;

import android.content.Context;
import android.net.http.X509TrustManagerExtensions;

import java.io.ByteArrayInputStream;
import java.security.KeyStore;
import java.security.cert.CertificateExpiredException;
import java.security.cert.CertificateFactory;
import java.security.cert.CertificateNotYetValidException;
import java.security.cert.CertificateParsingException;
import java.security.cert.X509Certificate;
import java.util.Arrays;
import java.util.Date;
import java.util.List;

import javax.net.ssl.TrustManager;
import javax.net.ssl.TrustManagerFactory;
import javax.net.ssl.X509TrustManager;

/**
 * The Java side that the Rust crate rustls-platform-verifier calls on Android (src/verification/android.rs of
 * that crate: this class and method name, this signature, the result codes): HTTPS certificates checked against
 * Android's own trust store (the system's and the user's CAs). gangli's own small version, so that no prebuilt
 * library goes into the app.
 */
public final class CertificateVerifier {
    // Keep in sync with the crate's VerifierStatus.
    private static final int OK = 0, UNAVAILABLE = 1, EXPIRED = 2, UNKNOWN_CERT = 3, INVALID_ENCODING = 5, INVALID_EXTENSION = 6;

    private static X509TrustManagerExtensions trust;

    private CertificateVerifier() {}

    private static synchronized X509TrustManagerExtensions trust() throws Exception {
        if (trust == null) {
            TrustManagerFactory f = TrustManagerFactory.getInstance(TrustManagerFactory.getDefaultAlgorithm());
            f.init((KeyStore) null);
            for (TrustManager t : f.getTrustManagers()) {
                if (t instanceof X509TrustManager) {
                    trust = new X509TrustManagerExtensions((X509TrustManager) t);
                    break;
                }
            }
        }
        return trust;
    }

    public static VerificationResult verifyCertificateChain(Context context, String serverName, String authMethod,
            String[] allowedEkus, byte[] ocspResponse, long time, byte[][] certChain) {
        X509Certificate[] chain = new X509Certificate[certChain.length];
        try {
            CertificateFactory cf = CertificateFactory.getInstance("X.509");
            for (int i = 0; i < certChain.length; i++) {
                chain[i] = (X509Certificate) cf.generateCertificate(new ByteArrayInputStream(certChain[i]));
            }
        } catch (Exception e) {
            return new VerificationResult(INVALID_ENCODING, String.valueOf(e.getMessage()));
        }
        try {
            chain[0].checkValidity(new Date(time));
        } catch (CertificateExpiredException | CertificateNotYetValidException e) {
            return new VerificationResult(EXPIRED, String.valueOf(e.getMessage()));
        }
        try {
            List<String> ekus = chain[0].getExtendedKeyUsage();
            if (ekus != null && !ekus.isEmpty()) {
                boolean allowed = false;
                for (String e : ekus) allowed |= Arrays.asList(allowedEkus).contains(e);
                if (!allowed) return new VerificationResult(INVALID_EXTENSION, "no allowed extended key usage");
            }
        } catch (CertificateParsingException e) {
            return new VerificationResult(INVALID_EXTENSION, String.valueOf(e.getMessage()));
        }
        X509TrustManagerExtensions t;
        try {
            t = trust();
        } catch (Exception e) {
            return new VerificationResult(UNAVAILABLE, String.valueOf(e.getMessage()));
        }
        if (t == null) return new VerificationResult(UNAVAILABLE, "no X.509 trust manager");
        try {
            t.checkServerTrusted(chain, authMethod, serverName);
            return new VerificationResult(OK, null);
        } catch (Exception e) {
            return new VerificationResult(UNKNOWN_CERT, String.valueOf(e.getMessage()));
        }
    }
}

package app.quietwire.usb;

import java.io.DataInputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.math.BigInteger;
import java.nio.ByteBuffer;
import java.security.*;
import java.security.interfaces.ECPublicKey;
import java.security.spec.*;
import java.util.Arrays;
import java.util.Locale;
import javax.crypto.*;
import javax.crypto.spec.*;

final class Session {
    private final SecretKeySpec audio;
    private final SecretKeySpec control;
    private int commands = 0;
    private final Cipher cipher;
    final String code;
    private final byte[] nonce = new byte[12];
    private int sequence = 0;

    private static void writeCoordinate(ByteBuffer dst, BigInteger n) {
        byte[] raw = n.toByteArray();
        int len = Math.min(32, raw.length);
        dst.position(dst.position() + 32 - len);
        dst.put(raw, raw.length - len, len);
    }

    // RFC 5869 with SHA-256, one output block per label.
    private static byte[] expand(byte[] prk, String label) throws GeneralSecurityException {
        Mac mac = Mac.getInstance("HmacSHA256");
        mac.init(new SecretKeySpec(prk, "HmacSHA256"));
        mac.update(label.getBytes(java.nio.charset.StandardCharsets.US_ASCII));
        return mac.doFinal(new byte[]{1});
    }

    Session(InputStream in, OutputStream out) throws Exception {
        byte[] magic = {'Q','W','0','1'};
        KeyPairGenerator gen = KeyPairGenerator.getInstance("EC");
        gen.initialize(new ECGenParameterSpec("secp256r1"));
        KeyPair pair = gen.generateKeyPair();
        ECPublicKey pub = (ECPublicKey)pair.getPublic();
        ByteBuffer mine = ByteBuffer.allocate(65);
        mine.put((byte)4);
        writeCoordinate(mine, pub.getW().getAffineX());
        writeCoordinate(mine, pub.getW().getAffineY());
        MessageDigest sha = MessageDigest.getInstance("SHA-256");
        out.write(magic);
        out.write(sha.digest(mine.array()));
        out.flush();
        byte[] pc = new byte[65];
        new DataInputStream(in).readFully(pc);
        if (pc[0] != 4) throw new InvalidKeyException();
        ECPoint point = new ECPoint(new BigInteger(1, Arrays.copyOfRange(pc,1,33)),
                                    new BigInteger(1, Arrays.copyOfRange(pc,33,65)));
        PublicKey peer = KeyFactory.getInstance("EC").generatePublic(new ECPublicKeySpec(point, pub.getParams()));
        KeyAgreement ka = KeyAgreement.getInstance("ECDH");
        ka.init(pair.getPrivate());
        ka.doPhase(peer,true);
        sha.update(magic);
        sha.update(mine.array());
        Mac mac = Mac.getInstance("HmacSHA256");
        mac.init(new SecretKeySpec(sha.digest(pc), "HmacSHA256"));
        byte[] secret = ka.generateSecret();
        byte[] prk = mac.doFinal(secret);
        Arrays.fill(secret, (byte)0);
        audio = new SecretKeySpec(expand(prk,"audio"), "AES");
        control = new SecretKeySpec(expand(prk,"control"), "AES");
        long n = (ByteBuffer.wrap(expand(prk,"check")).getInt() & 0xffffffffL) % 1000000;
        code = String.format(Locale.ROOT, "%03d %03d", n / 1000, n % 1000);
        Arrays.fill(prk, (byte)0);
        cipher = Cipher.getInstance("AES/GCM/NoPadding");
        out.write(mine.array());
        out.flush();
    }

    boolean readLive(InputStream in) throws Exception {
        if (commands == -1) throw new IllegalStateException();
        byte[] packet = new byte[17];
        new DataInputStream(in).readFully(packet);
        byte[] iv = ByteBuffer.allocate(12).putInt(8, commands++).array();
        Cipher decode = Cipher.getInstance("AES/GCM/NoPadding");
        decode.init(Cipher.DECRYPT_MODE, control, new GCMParameterSpec(128,iv));
        byte value = decode.doFinal(packet)[0];
        if (value != 0 && value != 1) throw new InvalidParameterException();
        return value == 1;
    }

    void send(byte[] pcm, byte[] encrypted, OutputStream out) throws Exception {
        if (sequence == -1 || pcm.length != 961) throw new IllegalStateException();
        ByteBuffer.wrap(nonce).putInt(8,sequence++);
        cipher.init(Cipher.ENCRYPT_MODE, audio, new GCMParameterSpec(128,nonce));
        int length = cipher.doFinal(pcm,0,pcm.length,encrypted,0);
        out.write(encrypted,0,length);
    }
}

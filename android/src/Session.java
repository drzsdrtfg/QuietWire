package app.quietwire.usb;

import java.io.IOException;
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

    Session(Framing.Channel channel) throws Exception {
        byte[] magic = {'Q','W','0','2'};
        KeyPairGenerator gen = KeyPairGenerator.getInstance("EC");
        gen.initialize(new ECGenParameterSpec("secp256r1"));
        KeyPair pair = gen.generateKeyPair();
        ECPublicKey pub = (ECPublicKey)pair.getPublic();
        ByteBuffer mine = ByteBuffer.allocate(65);
        mine.put((byte)4);
        writeCoordinate(mine, pub.getW().getAffineX());
        writeCoordinate(mine, pub.getW().getAffineY());
        MessageDigest sha = MessageDigest.getInstance("SHA-256");
        byte[] hello=ByteBuffer.allocate(36).put(magic).put(sha.digest(mine.array())).array();
        byte[] pc=null;
        for(int i=0;i<180 && pc==null;i++){
            channel.send(Framing.HELLO,hello);
            pc=channel.receive(Framing.PC_KEY,500);
        }
        if(pc==null)throw new IOException("No PC response");
        if (pc.length!=65 || pc[0] != 4) throw new InvalidKeyException();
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
        channel.send(Framing.PHONE_KEY,mine.array());
    }

    static final class ControlTimeout extends IOException {}
    static final class Stopped extends IOException {}
    // An authenticated stop or missing heartbeat ends the entire session.
    boolean readLive(Framing.Channel channel) throws Exception {
        byte[] packet=channel.receive(Framing.CONTROL,1800);
        if(packet==null)throw new ControlTimeout();
        if(packet.length!=21)throw new IOException();
        int n=ByteBuffer.wrap(packet).getInt();
        if(n<commands || n==Integer.MAX_VALUE)throw new IOException();
        byte[] iv=ByteBuffer.allocate(12).putInt(8,n).array();
        Cipher decode=Cipher.getInstance("AES/GCM/NoPadding");
        decode.init(Cipher.DECRYPT_MODE,control,new GCMParameterSpec(128,iv));
        byte value=decode.doFinal(packet,4,17)[0];
        commands=n+1;
        if(value==2)throw new Stopped();
        if(value!=0 && value!=1)throw new IOException();
        return value==1;
    }

    void send(byte[] payload,byte[] encrypted,Framing.Channel channel) throws Exception {
        if(sequence==Integer.MAX_VALUE || encrypted.length!=payload.length+20)throw new IOException();
        ByteBuffer.wrap(encrypted).putInt(sequence);
        ByteBuffer.wrap(nonce).putInt(8,sequence++);
        cipher.init(Cipher.ENCRYPT_MODE,audio,new GCMParameterSpec(128,nonce));
        cipher.doFinal(payload,0,payload.length,encrypted,4);
        channel.send(Framing.AUDIO,encrypted);
    }
}

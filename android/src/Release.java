package app.quietwire.usb;

import java.io.*;
import java.math.BigInteger;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.security.*;
import java.security.spec.RSAPublicKeySpec;
import java.util.Arrays;
import javax.net.ssl.HttpsURLConnection;

// The only network client in the phone app. The manifest contains no URLs.
final class Release {
    private static final String ROOT="https://github.com/drzsdrtfg/QuietWire/releases/";
    final String version;
    final int code, size;
    private final String hash;

    private Release(String[] fields) throws IOException {
        version=fields[1];
        code=Integer.parseInt(fields[2]);
        size=Integer.parseInt(fields[5]);
        hash=fields[6];
        if(!version.matches("[0-9]{1,5}\\.[0-9]{1,5}\\.[0-9]{1,5}") ||
           code<1 || size<1 || size>16*1024*1024 || !hash.matches("[a-f0-9]{64}"))
            throw new IOException("Invalid release metadata");
    }
    static Release verify(byte[] signed,byte[] modulus) throws Exception {
        int n=signed.length-384;
        if(n<1 || n>512 || modulus.length!=384)throw new SignatureException();
        Signature verifier=Signature.getInstance("SHA256withRSA");
        verifier.initVerify(KeyFactory.getInstance("RSA").generatePublic(
            new RSAPublicKeySpec(new BigInteger(1,modulus),BigInteger.valueOf(65537))));
        verifier.update(signed,0,n);
        if(!verifier.verify(signed,n,384))throw new SignatureException();
        String[] parts=new String(signed,0,n,StandardCharsets.US_ASCII).split(" ",-1);
        if(parts.length!=7 || !"QWU1".equals(parts[0]))throw new SignatureException();
        return new Release(parts);
    }
    static Release latest(byte[] key) throws Exception {
        return verify(get(new URL(ROOT+"latest/download/QuietWire.qwu"),896),key);
    }
    void verifyApk(byte[] bytes) throws Exception {
        if(bytes.length!=size || !Arrays.equals(MessageDigest.getInstance("SHA-256").digest(bytes),
                toDigest(hash)))throw new SignatureException();
    }
    private static byte[] toDigest(String hash) {
        byte[] bytes=new byte[32];
        for(int i=0;i<32;i++)bytes[i]=(byte)Integer.parseInt(hash.substring(i*2,i*2+2),16);
        return bytes;
    }
    byte[] download() throws Exception {
        byte[] bytes=get(new URL(ROOT+"download/v"+version+"/QuietWire.apk"),size);
        verifyApk(bytes);
        return bytes;
    }
    static boolean allowed(URL url){
        return "https".equals(url.getProtocol()) && url.getUserInfo()==null &&
            (url.getPort()==-1 || url.getPort()==443) &&
            ("github.com".equals(url.getHost()) && url.getPath().startsWith("/drzsdrtfg/QuietWire/releases/")
            || "release-assets.githubusercontent.com".equals(url.getHost()));
    }
    private static byte[] get(URL url,int limit) throws IOException {
        long start=System.nanoTime();
        for(int hop=0;hop<5 && allowed(url);hop++){
            HttpsURLConnection c=(HttpsURLConnection)url.openConnection();
            try {
                c.setConnectTimeout(10000);c.setReadTimeout(15000);
                c.setInstanceFollowRedirects(false);c.setUseCaches(false);
                c.setRequestProperty("Accept-Encoding","identity");
                c.setRequestProperty("User-Agent","QuietWire");
                int status=c.getResponseCode();
                if(status==302 || status==301 || status==307 || status==308){
                    String next=c.getHeaderField("Location");
                    if(next==null || next.length()>8192)throw new IOException();
                    url=new URL(url,next);
                    continue;
                }
                if(status!=200 || c.getContentLengthLong()>limit)throw new IOException();
                try(InputStream in=c.getInputStream()){
                    ByteArrayOutputStream data=new ByteArrayOutputStream();
                    byte[] buf=new byte[16384];
                    int count;
                    while((count=in.read(buf))!=-1) {
                        if(data.size()+count>limit || Thread.currentThread().isInterrupted() ||
                           System.nanoTime()-start>120000000000L)throw new IOException();
                        data.write(buf,0,count);
                    }
                    return data.toByteArray();
                }
            } finally { c.disconnect(); }
        }
        throw new IOException("Untrusted redirect");
    }
}

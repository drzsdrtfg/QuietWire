package app.quietwire.usb;

import java.net.URL;
import java.nio.file.*;
import java.security.SignatureException;
import java.util.Arrays;

public final class ReleaseTest {
    private static void rejected(byte[] data,byte[] key) throws Exception {
        try {
            Release.verify(data,key);
            throw new AssertionError("Accepted invalid signature");
        } catch(SignatureException expected){}
    }
    public static void main(String[] args) throws Exception {
        byte[] key=Files.readAllBytes(Paths.get("android/res/raw/update_key.bin"));
        byte[] manifest=Files.readAllBytes(Paths.get("dist/QuietWire.qwu"));
        byte[] apk=Files.readAllBytes(Paths.get("dist/QuietWire.apk"));
        Release r=Release.verify(manifest,key);
        r.verifyApk(apk);
        if(r.code<1 || r.size!=apk.length)throw new AssertionError();
        rejected(Arrays.copyOf(manifest,200),key);
        manifest[6]^=1;
        rejected(manifest,key);
        for(String url:new String[]{"http://github.com/drzsdrtfg/QuietWire/releases/",
                "https://github.com@example.org/a","https://github.com/other/app",
                "https://release-assets.githubusercontent.com.evil.test/file"}){
            if(Release.allowed(new URL(url)))throw new AssertionError();
        }
        if(args.length==1 && "online".equals(args[0])){
            Release online=Release.latest(key);
            if(!online.version.equals(r.version) || online.code!=r.code ||
               !Arrays.equals(online.download(),apk))throw new AssertionError("Published Android update mismatch");
        }
        apk[100]^=1;
        try {
            r.verifyApk(apk);
            throw new AssertionError("Accepted tampered APK");
        } catch(SignatureException expected){}
        System.out.println("Verified Android update "+r.version+" and rejected modified files");
    }
}

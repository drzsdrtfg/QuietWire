package app.quietwire.usb;

import android.app.*;
import android.content.*;
import android.content.pm.*;
import android.net.Uri;
import android.os.Build;
import android.provider.Settings;
import android.widget.Button;
import java.io.*;
import java.lang.ref.WeakReference;
import java.security.SignatureException;

// Only an explicit tap in the idle screen starts a check. No scheduled tasks.
public final class Updates {
    private final MainActivity owner;
    private final Button check, pair;
    private Thread task;
    private boolean visible, waiting;
    private long committingUntil;
    private Release offer;
    private Runnable pending;
    private int sessionId=-1;
    private static WeakReference<Updates> active=new WeakReference<>(null);

    Updates(MainActivity owner, Button check, Button pair){
        this.owner=owner;this.check=check;this.pair=pair;
    }
    boolean busy(){return task!=null || android.os.SystemClock.elapsedRealtime()<committingUntil;}
    void resume(){
        visible=true;
        if(pending!=null){Runnable r=pending;pending=null;r.run();}
        if(waiting){
            waiting=false;
            if(owner.getPackageManager().canRequestPackageInstalls())confirm();
            else notice("Installation permission was declined. No update was installed.");
        }
    }
    void pause(){visible=false;}
    void close(){
        visible=false;
        if(task!=null)task.interrupt();
        if(active.get()==this)active.clear();
    }
    private void foreground(Runnable action){
        if(owner.isDestroyed() || owner.isFinishing())return;
        if(visible)action.run();else pending=action;
    }
    private void notice(String text){
        new AlertDialog.Builder(owner).setTitle("QuietWire updates").setMessage(text)
            .setPositiveButton("OK",null).show();
    }
    private interface Work { Runnable execute() throws Exception; }
    private void start(String label, Work work){
        if(busy() || MicService.current!=null || MicService.state!=MicService.IDLE)return;
        check.setEnabled(false);pair.setEnabled(false);check.setText(label);
        task=new Thread(()->{
            Runnable result;
            try {result=work.execute();}
            catch(SignatureException e){result=()->notice("Update verification failed. Nothing was installed.");}
            catch(Exception e){result=()->notice("Could not complete the update. Check your connection and free space, then try again.");}
            Runnable action=result;
            owner.runOnUiThread(()->foreground(()->{
                task=null;check.setEnabled(true);pair.setEnabled(true);
                check.setText("Check GitHub for updates");
                action.run();
            }));
        },"QuietWire update");
        task.start();
    }
    void check(){
        offer=null;
        start("Checking GitHub…",()->{
            byte[] key=new byte[384];
            try(DataInputStream in=new DataInputStream(owner.getResources().openRawResource(R.raw.update_key))){
                in.readFully(key);
            }
            Release next=Release.latest(key);
            long installed=codeOf(owner.getPackageManager().getPackageInfo(owner.getPackageName(),0));
            return ()->{
                if(next.code<=installed)notice("You have the latest Android version.");
                else {offer=next;confirm();}
            };
        });
    }
    private void confirm(){
        if(offer==null || MicService.current!=null || busy())return;
        boolean allowed=owner.getPackageManager().canRequestPackageInstalls();
        new AlertDialog.Builder(owner).setTitle("QuietWire "+offer.version)
            .setMessage(allowed?"Download from GitHub and verify the update? Android will ask you to confirm installation.":
                "To install this update, allow QuietWire to request app installs in Android settings. You can turn this off again afterwards.")
            .setNegativeButton("Cancel",null)
            .setPositiveButton(allowed?"Download":"Open settings",(d,i)->{
                if(allowed)download(offer);
                else try {
                    waiting=true;
                    owner.startActivity(new Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                        Uri.parse("package:"+owner.getPackageName())));
                } catch(RuntimeException e){waiting=false;notice("Open Install unknown apps in Android settings and select QuietWire.");}
            }).show();
    }
    private void download(Release next){
        start("Downloading and verifying…",()->{
            byte[] apk=next.download();
            verifyIdentity(apk,next);
            return ()->{
                if(MicService.current!=null || owner.isDestroyed())return;
                try {install(apk);}
                catch(Exception e){notice("Android could not start the installer. Check install permission and storage.");}
            };
        });
    }
    private static android.content.pm.Signature[] signers(PackageInfo info) {
        if(Build.VERSION.SDK_INT>=28)
            return info.signingInfo==null?null:info.signingInfo.getApkContentsSigners();
        return info.signatures;
    }
    private static long codeOf(PackageInfo info) {
        return Build.VERSION.SDK_INT>=28?info.getLongVersionCode():info.versionCode;
    }
    // Parse only after verifying the signed release hash. The same bytes stay
    // in memory for PackageInstaller. No external storage or shared file URI.
    private void verifyIdentity(byte[] apk,Release next) throws Exception {
        File file=File.createTempFile("update-",".apk",owner.getCacheDir());
        try {
            try(FileOutputStream output=new FileOutputStream(file)){output.write(apk);}
            PackageManager pm=owner.getPackageManager();
            int flags=Build.VERSION.SDK_INT>=28?PackageManager.GET_SIGNING_CERTIFICATES:PackageManager.GET_SIGNATURES;
            PackageInfo current=pm.getPackageInfo(owner.getPackageName(),flags);
            PackageInfo incoming=pm.getPackageArchiveInfo(file.getAbsolutePath(),flags);
            if(incoming==null || !owner.getPackageName().equals(incoming.packageName)
                || !next.version.equals(incoming.versionName) || codeOf(incoming)!=next.code
                || codeOf(incoming)<=codeOf(current))throw new SignatureException();
            android.content.pm.Signature[] a=signers(current), b=signers(incoming);
            if(a==null || b==null || a.length!=1 || b.length!=1 || !a[0].equals(b[0]))
                throw new SignatureException();
        } finally { file.delete(); }
    }
    private void install(byte[] apk) throws IOException {
        PackageInstaller installer=owner.getPackageManager().getPackageInstaller();
        PackageInstaller.SessionParams params=new PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL);
        params.setAppPackageName(owner.getPackageName());
        params.setSize(apk.length);
        if(Build.VERSION.SDK_INT>=33)params.setPackageSource(PackageInstaller.PACKAGE_SOURCE_DOWNLOADED_FILE);
        if(Build.VERSION.SDK_INT>=31)params.setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_REQUIRED);
        int id=installer.createSession(params);
        boolean committed=false;
        try(PackageInstaller.Session session=installer.openSession(id)){
            try(OutputStream out=session.openWrite("base.apk",0,apk.length)){
                out.write(apk);session.fsync(out);
            }
            // PackageInstaller supplies the result extras. Keep this mutable token
            // scoped to a private, explicit component and one session.
            Intent reply=new Intent(owner,Result.class).setAction(owner.getPackageName()+".UPDATE."+id);
            int flags=PendingIntent.FLAG_CANCEL_CURRENT;
            if(Build.VERSION.SDK_INT>=31)flags|=PendingIntent.FLAG_MUTABLE;
            PendingIntent callback=PendingIntent.getBroadcast(owner,id,reply,flags);
            sessionId=id;
            active=new WeakReference<>(this);
            session.commit(callback.getIntentSender());
            committingUntil=android.os.SystemClock.elapsedRealtime()+15000;
            committed=true;
        } finally {if(!committed)installer.abandonSession(id);}
    }

    public static final class Result extends BroadcastReceiver {
        @Override public void onReceive(Context context, Intent reply){
            Updates u=active.get();
            if(u==null || u.sessionId<0 || !((context.getPackageName()+".UPDATE."+u.sessionId).equals(reply.getAction()))
                    || reply.getIntExtra(PackageInstaller.EXTRA_SESSION_ID,-1)!=u.sessionId)return;
            int status=reply.getIntExtra(PackageInstaller.EXTRA_STATUS,PackageInstaller.STATUS_FAILURE);
            u.committingUntil=0;
            if(status==PackageInstaller.STATUS_PENDING_USER_ACTION){
                Intent prompt=reply.getParcelableExtra(Intent.EXTRA_INTENT);
                u.foreground(()->{
                    if(MicService.current!=null || prompt==null){u.notice("Android did not open the installer. Please try again.");return;}
                    try{u.owner.startActivity(prompt);}
                    catch(RuntimeException e){u.notice("Android could not show the update confirmation.");}
                });
            } else {
                active.clear();u.sessionId=-1;
                if(status==PackageInstaller.STATUS_FAILURE_BLOCKED)
                    u.foreground(()->u.notice("Android blocked this update. Leave Play Protect enabled and report the exact warning and version to the developer. Your current app is unchanged."));
                else if(status!=PackageInstaller.STATUS_SUCCESS)
                    u.foreground(()->u.notice("Update cancelled or rejected by Android. Your current version is unchanged."));
            }
        }
    }
}

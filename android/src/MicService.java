package app.quietwire.usb;

import android.app.*;
import android.content.Intent;
import android.media.*;
import android.net.*;
import android.os.*;
import android.system.*;
import java.io.*;
import java.util.Arrays;

public final class MicService extends Service {
    static final int IDLE=0, READY=1, VERIFY=2, LIVE=3, MUTED=4;
    static volatile int state=IDLE, peak;
    static volatile String detail="", code="";
    static volatile MicService current;
    private static final String CHANNEL="mic";
    private volatile boolean done, approved, live;
    private volatile LocalSocket connection;
    private volatile String exit="USB disconnected. Your microphone is off.";
    private NotificationManager manager;
    private Thread worker;

    public IBinder onBind(Intent intent) { return null; }

    private Notification notice(String title) {
        PendingIntent open = PendingIntent.getActivity(this,0,new Intent(this, MainActivity.class),
                PendingIntent.FLAG_IMMUTABLE);
        PendingIntent stop = PendingIntent.getService(this,1,new Intent(this, MicService.class)
                .setAction("STOP"), PendingIntent.FLAG_IMMUTABLE);
        return new Notification.Builder(this,CHANNEL).setContentTitle("QuietWire")
                .setContentText(title).setOngoing(true).setOnlyAlertOnce(true)
                .setSmallIcon(R.drawable.wave).setContentIntent(open)
                .addAction(new Notification.Action.Builder((android.graphics.drawable.Icon)null,"Stop",stop).build())
                .build();
    }

    public int onStartCommand(Intent intent,int flags,int id) {
        if (intent == null || "STOP".equals(intent.getAction())) {
            stopMic();
            return START_NOT_STICKY;
        }
        if (current != null) return START_NOT_STICKY;
        manager=getSystemService(NotificationManager.class);
        NotificationChannel channel=new NotificationChannel(CHANNEL,"USB microphone",NotificationManager.IMPORTANCE_LOW);
        channel.setShowBadge(false);
        manager.createNotificationChannel(channel);
        try {
            startForeground(1,notice("Waiting for your PC · microphone off"));
        } catch (RuntimeException e) {
            detail="Allow microphone access and try again with QuietWire visible.";
            stopSelf();
            return START_NOT_STICKY;
        }
        detail="";
        current=this;
        state=READY;
        worker=new Thread(this::run,"QuietWire audio");
        worker.start();
        return START_NOT_STICKY;
    }

    void approve(String displayed) {
        if (!done && current==this && state==VERIFY && code.equals(displayed)) approved=true;
    }
    void stopMic() {
        exit="Microphone stopped.";
        disconnect();
        stopSelf();
    }
    private void disconnect() {
        done=true;
        LocalSocket s=connection;
        if(s!=null) {
            try {s.shutdownInput();} catch(Exception ignored){}
            try {s.shutdownOutput();} catch(Exception ignored){}
        }
    }

    public void onDestroy() {
        disconnect();
        if(current==this) {
            current=null;
            peak=0;
            code="";
            detail=exit;
            state=IDLE;
        }
        stopForeground(STOP_FOREGROUND_REMOVE);
        super.onDestroy();
    }

    private void update(int next,String title) {
        if (current!=this || done || next==state) return;
        state=next;
        manager.notify(1,notice(title));
    }

    private LocalSocket accept() throws Exception {
        try (LocalServerSocket server=new LocalServerSocket("app.quietwire.usb.v1")) {
            StructPollfd fd=new StructPollfd();
            fd.fd=server.getFileDescriptor();
            fd.events=(short)OsConstants.POLLIN;
            StructPollfd[] fds={fd};
            long end=SystemClock.elapsedRealtime()+120000;
            while (!done && SystemClock.elapsedRealtime()<end) {
                if (Os.poll(fds,250)<=0) continue;
                LocalSocket candidate=server.accept();
                // Production Android adbd runs as shell. Reject app UIDs and rooted adbd.
                if (candidate.getPeerCredentials().getUid()==2000) return candidate;
                candidate.close();
            }
        }
        return null;
    }

    private void run() {
        try (LocalSocket socket=accept()) {
            if (done) return;
            if (socket==null) {exit="No USB connection. Tap Prepare USB to try again."; return;}
            connection=socket;
            socket.setSoTimeout(5000);
            InputStream in=socket.getInputStream();
            OutputStream out=socket.getOutputStream();
            Session session=new Session(in,out);
            live=session.readLive(in);
            if(done) return;
            code=session.code;
            update(VERIFY,"Compare the codes on both screens");
            Thread control=new Thread(()->{
                try { while(!done) live=session.readLive(in); }
                catch(Exception e) { disconnect(); }
            },"QuietWire controls");
            control.start();
            byte[] audio=new byte[961], encrypted=new byte[977];
            long end=SystemClock.elapsedRealtime()+90000;
            audio[0]=2;
            while (!done && !approved) {
                if(SystemClock.elapsedRealtime()>=end){exit="Confirmation timed out. Try again.";return;}
                session.send(audio,encrypted,out);
                Thread.sleep(100);
            }
            if (!done && approved) stream(session,out,audio,encrypted);
        } catch(Exception e) {
            if(!done && state==READY) exit="USB pairing failed. Check the connection and try again.";
        } finally {
            disconnect();
            if(current==this) stopSelf();
        }
    }

    private AudioRecord openMic() {
        int min=AudioRecord.getMinBufferSize(48000,AudioFormat.CHANNEL_IN_MONO,AudioFormat.ENCODING_PCM_16BIT);
        if(min<=0) throw new IllegalStateException();
        AudioRecord mic=new AudioRecord(MediaRecorder.AudioSource.VOICE_RECOGNITION,
                48000,AudioFormat.CHANNEL_IN_MONO,AudioFormat.ENCODING_PCM_16BIT,Math.max(min*2,3840));
        try {
            if(mic.getState()!=AudioRecord.STATE_INITIALIZED) throw new IllegalStateException();
            mic.startRecording();
            if(mic.getRecordingState()!=AudioRecord.RECORDSTATE_RECORDING) throw new IllegalStateException();
            return mic;
        } catch (RuntimeException e) {
            mic.release();
            throw e;
        }
    }

    private void stream(Session session,OutputStream out,byte[] audio,byte[] encrypted) throws Exception {
        android.os.Process.setThreadPriority(android.os.Process.THREAD_PRIORITY_AUDIO);
        AudioRecord mic=null;
        try {
            while(!done) {
                if(!live) {
                    if(mic!=null){mic.release();mic=null;}
                    update(MUTED,"Muted on PC · microphone off");
                    peak=0;
                    Arrays.fill(audio,(byte)0);
                    session.send(audio,encrypted,out);
                    Thread.sleep(40);
                    continue;
                }
                if(mic==null) {
                    try {mic=openMic();}
                    catch(RuntimeException e){exit="Cannot start the mic. Check permission and close other recording apps.";return;}
                    update(LIVE,"Live · streaming over USB");
                }
                audio[0]=1;
                int offset=1;
                while(offset<audio.length && live && !done) {
                    int n=mic.read(audio,offset,audio.length-offset,AudioRecord.READ_BLOCKING);
                    if(n<=0){exit="Microphone unavailable. Try again.";return;}
                    offset+=n;
                }
                if(done || !live) continue;
                int max=0;
                for(int i=1;i<960;i+=2)
                    max=Math.max(max,Math.abs((audio[i]&255) | (audio[i+1]<<8)));
                peak=max;
                session.send(audio,encrypted,out);
            }
        } finally {
            if(mic!=null) mic.release();
            Arrays.fill(audio,(byte)0);
        }
    }
}

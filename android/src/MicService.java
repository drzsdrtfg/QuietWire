package app.quietwire.usb;

import android.app.*;
import android.content.Intent;
import android.media.*;
import android.os.*;
import java.io.*;
import java.util.Arrays;

public final class MicService extends Service {
    static final int IDLE=0, READY=1, VERIFY=2, LIVE=3, MUTED=4;
    static volatile int state=IDLE, peak;
    static volatile String detail="", code="";
    static volatile MicService current;
    private static final String CHANNEL="mic";
    private volatile boolean done, approved, live;
    private final UsbLink connection=new UsbLink();
    private volatile boolean locked, lossless, protect, preferRaw;
    private volatile AudioRecord recorder;
    static volatile boolean phoneLock,remotePaused,fullQuality,protectedAudio,rawActive;
    static volatile long connectedAt;
    private volatile String exit="USB disconnected. Your microphone is off.";
    private NotificationManager manager;
    private Thread worker;
    private PowerManager.WakeLock cpu;
    private synchronized void keepSessionAwake() {
        if(done || !approved)return;
        cpu=getSystemService(PowerManager.class).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK,"QuietWire:USB");
        cpu.setReferenceCounted(false);
        cpu.acquire();
    }
    private synchronized void releaseCpu(){
        if(cpu!=null && cpu.isHeld())cpu.release();
        cpu=null;
    }
    private void lostControls(Exception cause) {
        if(!done){
            if(cause instanceof Session.ControlTimeout)exit="PC heartbeat timed out. Check USB MIDI and pair again.";
            else if(cause instanceof Session.Stopped)exit="The PC ended this session.";
            else if(cause instanceof java.security.GeneralSecurityException)exit="Invalid PC authentication. Session stopped.";
            else exit="USB control channel closed. Check the cable and MIDI mode.";
        }
        disconnect();
    }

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
        locked=intent.getBooleanExtra("muted",false);
        fullQuality=lossless=intent.getBooleanExtra("lossless",false);
        protectedAudio=protect=!lossless && intent.getBooleanExtra("protect",false);
        preferRaw=intent.getBooleanExtra("raw",false);
        rawActive=false;
        phoneLock=locked;remotePaused=false;connectedAt=0;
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
    void toggleLock(){
        if(done || !approved)return;
        locked=!locked;
        phoneLock=locked;
        // The capture loop releases the recorder on its next 10 ms block.
    }

    private void stopRecording(){
        AudioRecord mic=recorder;
        if(mic!=null)try{mic.stop();}catch(RuntimeException ignored){}
    }

    private void disconnect() {
        done=true;
        connection.cancel();
        releaseCpu();
        stopRecording();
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

    private void run() {
        try(UsbLink link=connection){
            link.open(this);
            if(done)return;
            Session session=new Session(link);
            live=session.readLive(link);
            if(done)return;
            code=session.code;
            update(VERIFY,"Compare the codes on both screens");
            Thread control=new Thread(()->{
                try{
                    while(!done){
                        live=session.readLive(link);
                        remotePaused=!live;
                    }
                }catch(Exception e){lostControls(e);}
            },"QuietWire controls");
            control.start();
            long end=SystemClock.elapsedRealtime()+90000;
            byte[] wait={2}, encrypted=new byte[21];
            while(!done && !approved){
                if(SystemClock.elapsedRealtime()>=end){exit="Confirmation timed out. Try again.";return;}
                session.send(wait,encrypted,link);
                Thread.sleep(100);
            }
            if(!done && approved){
                keepSessionAwake();
                connectedAt=SystemClock.elapsedRealtime();
                stream(session,link);
            }
        } catch(Exception e){
            if(!done && state==READY)exit="Could not pair. Select MIDI in USB settings and open QuietWire on Windows.";
            else if(!done)exit="USB audio transfer stopped. Recheck MIDI and pair again.";
        } finally{
            disconnect();
            if(current==this)stopSelf();
        }
    }

    private AudioRecord openMic(){
        if(preferRaw){
            try{
                AudioRecord mic=startSource(MediaRecorder.AudioSource.UNPROCESSED);
                rawActive=true;
                return mic;
            }catch(RuntimeException ignored){}
        }
        rawActive=false;
        return startSource(MediaRecorder.AudioSource.VOICE_RECOGNITION);
    }

    private AudioRecord startSource(int source) {
        int min=AudioRecord.getMinBufferSize(48000,AudioFormat.CHANNEL_IN_MONO,AudioFormat.ENCODING_PCM_16BIT);
        if(min<=0) throw new IllegalStateException();
        AudioRecord mic=new AudioRecord(source,
                48000,AudioFormat.CHANNEL_IN_MONO,AudioFormat.ENCODING_PCM_16BIT,Math.max(min*2,15360));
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

    private void stream(Session session,UsbLink link) throws Exception {
        android.os.Process.setThreadPriority(android.os.Process.THREAD_PRIORITY_AUDIO);
        VoiceCodec codec=new VoiceCodec();
        short[] samples=new short[480];
        byte[] audio=new byte[lossless?961:protect?248:244], encrypted=new byte[audio.length+20];
        byte[] paused=new byte[1], sealedPause=new byte[21];
        long lastRestart=-30000;
        try{
            while(!done){
                if(locked || !live){
                    if(recorder!=null){
                        recorder.release();recorder=null;
                        Arrays.fill(samples,(short)0);
                        Arrays.fill(audio,(byte)0);
                        codec.reset();
                    }
                    peak=0;
                    update(MUTED,"Muted · microphone off");
                    paused[0]=(byte)(locked?3:0);
                    session.send(paused,sealedPause,link);
                    Thread.sleep(40);
                    continue;
                }
                if(recorder==null){
                    try{recorder=openMic();}
                    catch(RuntimeException e){exit="Cannot start the mic. Check permission and close other recording apps.";return;}
                    update(LIVE,"Live · streaming over USB MIDI");
                }
                int offset=0;
                while(offset<samples.length && !done && !locked && live){
                    int n=recorder.read(samples,offset,samples.length-offset,AudioRecord.READ_BLOCKING);
                    if(n<=0){
                        if(done || locked || !live)break;
                        long now=SystemClock.elapsedRealtime();
                        if(n==AudioRecord.ERROR_DEAD_OBJECT && now-lastRestart>=30000){
                            lastRestart=now;
                            recorder.release();recorder=null;
                            Arrays.fill(samples,(short)0);
                            Arrays.fill(audio,(byte)0);
                            codec.reset();
                            peak=0;
                            paused[0]=0;
                            session.send(paused,sealedPause,link);
                            Thread.sleep(80);
                            break;
                        }
                        exit="Phone microphone stopped. Check audio input and other recording apps.";return;
                    }
                    offset+=n;
                }
                if(done || locked || !live || offset!=samples.length)continue;
                int max=0;
                for(short sample:samples)max=Math.max(max,Math.abs((int)sample));
                peak=max;
                if(lossless){
                    audio[0]=4;
                    for(int i=0;i<samples.length;i++){
                        audio[1+2*i]=(byte)samples[i];
                        audio[2+2*i]=(byte)(samples[i]>>8);
                    }
                }else if(protect)codec.protect(samples,audio);
                else codec.encode(samples,audio);
                if(!done && !locked && live)session.send(audio,encrypted,link);
            }
        }finally{
            if(recorder!=null){recorder.release();recorder=null;}
            Arrays.fill(samples,(short)0);
            Arrays.fill(audio,(byte)0);
            codec.reset();
        }
    }
}

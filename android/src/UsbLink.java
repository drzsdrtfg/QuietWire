package app.quietwire.usb;

import android.content.Context;
import android.media.midi.*;
import android.os.*;
import java.io.*;
import java.util.concurrent.*;

// USB peripheral ports have no host-side UsbDevice. Exclude Bluetooth, app
// ports and physical instruments attached to the phone in host mode.
final class UsbLink implements Framing.Channel, Closeable {
    private static final class Packet {
        final int kind;
        final byte[] data;
        Packet(int kind,byte[] data){this.kind=kind;this.data=data;}
    }
    private final ArrayBlockingQueue<Packet> inbox=new ArrayBlockingQueue<>(8);
    private final byte[] wire=new byte[1140];
    private final CountDownLatch opened=new CountDownLatch(1);
    private volatile boolean closed;
    private MidiDevice device;
    private MidiInputPort sender;
    private MidiOutputPort receiver;

    static MidiDeviceInfo find(Context context){
        MidiManager manager=context.getSystemService(MidiManager.class);
        if(manager==null)return null;
        MidiDeviceInfo candidate=null;
        for(MidiDeviceInfo info:manager.getDevices()){
            if(info.getType()!=MidiDeviceInfo.TYPE_USB || info.getInputPortCount()!=1 ||
               info.getOutputPortCount()!=1 || info.getProperties().get(MidiDeviceInfo.PROPERTY_USB_DEVICE)!=null)continue;
            if(candidate!=null)return null;
            candidate=info;
        }
        return candidate;
    }

    private static void release(Closeable c){
        if(c!=null)try{c.close();}catch(Exception ignored){}
    }

    void open(Context context) throws Exception {
        MidiManager manager=context.getSystemService(MidiManager.class);
        MidiDeviceInfo info=find(context);
        if(manager==null || info==null)throw new IOException();
        manager.openDevice(info,d->{
            synchronized(this){
                if(closed)release(d);
                else device=d;
            }
            opened.countDown();
        },new Handler(Looper.getMainLooper()));
        if(!opened.await(4,TimeUnit.SECONDS) || closed || device==null)throw new IOException();
        receiver=device.openOutputPort(0);
        sender=device.openInputPort(0);
        if(receiver==null || sender==null)throw new IOException();
        Framing.Decoder decoder=new Framing.Decoder((kind,body)->{
            if((kind==Framing.PC_KEY && body.length==65) || (kind==Framing.CONTROL && body.length==21)){
                if(!inbox.offer(new Packet(kind,body)))cancel();
            }
        });
        receiver.connect(new MidiReceiver(){
            public void onSend(byte[] bytes,int offset,int count,long timestamp){
                for(int i=offset;!closed && i<offset+count;i++)decoder.push(bytes[i]);
            }
        });
    }

    @Override public void send(int kind,byte[] data) throws IOException {
        if(closed)throw new IOException();
        int n=Framing.encode(kind,data,wire);
        sender.send(wire,0,n);
    }
    @Override public byte[] receive(int expected,int timeoutMs) throws IOException {
        long end=SystemClock.elapsedRealtime()+timeoutMs;
        while(!closed){
            long left=end-SystemClock.elapsedRealtime();
            if(left<=0)return null;
            try {
                Packet msg=inbox.poll(left,TimeUnit.MILLISECONDS);
                if(msg==null)return null;
                if(msg.kind==expected)return msg.data;
            }catch(InterruptedException e){Thread.currentThread().interrupt();throw new IOException();}
        }
        throw new IOException();
    }
    void cancel(){
        closed=true;
        opened.countDown();
        inbox.offer(new Packet(0,null));
    }
    @Override public void close(){
        cancel();
        synchronized(this){release(sender);release(receiver);release(device);device=null;}
    }
}

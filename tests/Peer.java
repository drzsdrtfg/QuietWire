package app.quietwire.usb;

import java.io.*;

// End-to-end test peer using the same codec, framing and crypto as Android.
public final class Peer implements Framing.Channel {
    private final byte[] out=new byte[1140];
    private byte[] next;
    private int type;
    private final Framing.Decoder decoder=new Framing.Decoder((k,b)->{type=k;next=b;});

    public void send(int kind,byte[] payload) throws IOException {
        int n=Framing.encode(kind,payload,out);
        for(int i=0;i<n;i+=31)System.out.write(out,i,Math.min(31,n-i));
        System.out.flush();
    }
    public byte[] receive(int expected,int timeoutMs) throws IOException {
        next=null;
        while(next==null){
            int b=System.in.read();
            if(b<0)throw new EOFException();
            decoder.push(b);
        }
        if(type!=expected)throw new IOException();
        return next;
    }
    public static void main(String[] args) throws Exception {
        Peer peer=new Peer();
        Session s=new Session(peer);
        System.err.println(s.code);
        if(!s.readLive(peer) || s.readLive(peer) || !s.readLive(peer))throw new AssertionError();
        for(byte state:new byte[]{2,0,3}) s.send(new byte[]{state},new byte[21],peer);
        VoiceCodec codec=new VoiceCodec();
        short[] samples=new short[480];
        for(int i=0;i<200;i++){
            byte[] raw=new byte[961];
            raw[0]=4;
            for(int j=0;j<480;j++){
                samples[j]=(short)Math.round(Math.sin((i*480+j)*2*Math.PI*440/48000)*14500);
                raw[j*2+1]=(byte)samples[j];
                raw[j*2+2]=(byte)(samples[j]>>8);
            }
            s.send(raw,new byte[981],peer);
            byte[] voice=new byte[244];
            codec.encode(samples,voice);
            s.send(voice,new byte[264],peer);
        }
        codec.reset();
        for(int i=0;i<5;i++){
            if(i==4)codec.reset();
            for(int j=0;j<480;j++)samples[j]=(short)(i*2000+3000);
            byte[] prot=new byte[248];
            codec.protect(samples,prot);
            s.send(prot,new byte[268],peer);
        }
        try{s.readLive(peer);throw new AssertionError("stop ignored");}catch(Session.Stopped expected){}
    }
}

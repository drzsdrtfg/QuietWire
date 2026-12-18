package app.quietwire.usb;

import java.io.IOException;

final class Framing {
    static final int HELLO=1, PHONE_KEY=2, PC_KEY=3, AUDIO=4, CONTROL=5;
    static final int MAX=981;
    interface Channel {
        void send(int kind, byte[] payload) throws IOException;
        byte[] receive(int expectedKind, int timeoutMs) throws IOException;
    }
    interface Receiver { void accept(int kind,byte[] payload); }

    static int encode(int kind,byte[] payload,byte[] out){
        if(payload.length>MAX || payload.length==0 || kind>127) throw new IllegalArgumentException();
        int at=0;
        out[at++]=(byte)0xf0; out[at++]=0x7d; out[at++]='Q'; out[at++]='W'; out[at++]=2;
        out[at++]=(byte)kind;
        for(int i=0;i<payload.length;){
            int mask=at++;
            out[mask]=0;
            for(int j=0;j<7 && i<payload.length;j++,i++){
                out[mask]|=((payload[i]&255)>>>7)<<j;
                out[at++]=(byte)(payload[i]&127);
            }
        }
        out[at++]=(byte)0xf7;
        return at;
    }

    static final class Decoder {
        private final byte[] wire=new byte[5+MAX+(MAX+6)/7];
        private final Receiver receiver;
        private int at=-1;
        Decoder(Receiver receiver){this.receiver=receiver;}
        void push(int b){
            b&=255;
            if(b==0xf0){at=0;return;}
            if(b>=0xf8 || at<0)return;
            if(b==0xf7){
                int len=at;
                at=-1;
                if(len<7 || wire[0]!=0x7d || wire[1]!='Q' || wire[2]!='W' || wire[3]!=2)return;
                int size=len-5-(len-5+7)/8;
                if(size<1 || size>MAX)return;
                byte[] result=new byte[size];
                int n=0;
                for(int i=5;i<len;){
                    int mask=wire[i++];
                    int count=Math.min(len-i,7);
                    if(count==0 || (mask>>count)!=0)return;
                    for(int j=0;j<count;j++)result[n++]=(byte)(wire[i++]|(((mask>>j)&1)<<7));
                }
                receiver.accept(wire[4],result);
            } else if(b>=128 || at==wire.length)at=-1;
            else wire[at++]=(byte)b;
        }
    }
}

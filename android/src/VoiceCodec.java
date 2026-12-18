package app.quietwire.usb;

// One independent IMA ADPCM block per 10 ms. Restart the predictor on every block
// so a lost USB message cannot corrupt the rest of the session.
final class VoiceCodec {
    private static final int[] STEP={7,8,9,10,11,12,13,14,16,17,19,21,23,25,28,31,34,37,41,45,
        50,55,60,66,73,80,88,97,107,118,130,143,157,173,190,209,230,253,279,307,337,371,
        408,449,494,544,598,658,724,796,876,963,1060,1166,1282,1411,1552,1707,1878,2066,
        2272,2499,2749,3024,3327,3660,4026,4428,4871,5358,5894,6484,7132,7845,8630,9493,
        10442,11487,12635,13899,15289,16818,18500,20350,22385,24623,27086,29794,32767};
    private static final int[] CHANGE={-1,-1,-1,-1,2,4,6,8};
    private int index=32;
    void encode(short[] input,byte[] frame){
        if(input.length!=480 || frame.length!=244)throw new IllegalArgumentException();
        int level=input[0];
        frame[0]=1;
        frame[1]=(byte)level;
        frame[2]=(byte)(level>>8);
        frame[3]=(byte)index;
        for(int i=1;i<input.length;i++){
            int diff=input[i]-level, bits=diff<0?8:0;
            diff=Math.abs(diff);
            int step=STEP[index], change=step>>3;
            for(int bit=4;bit>0;bit>>=1,step>>=1){
                if(diff>=step){bits|=bit;diff-=step;change+=step;}
            }
            level=Math.max(-32768,Math.min(32767,level+((bits&8)==0?change:-change)));
            index=Math.max(0,Math.min(88,index+CHANGE[bits&7]));
            int pos=4+(i-1)/2;
            if((i&1)==1)frame[pos]=(byte)bits;
            else frame[pos]|=(byte)(bits<<4);
        }
    }
}

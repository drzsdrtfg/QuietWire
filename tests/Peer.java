package app.quietwire.usb;

public class Peer {
    public static void main(String[] args) throws Exception {
        Session s = new Session(System.in, System.out);
        System.err.println(s.code);
        if (!s.readLive(System.in) || s.readLive(System.in) || !s.readLive(System.in)) throw new AssertionError();
        byte[] raw = new byte[961];
        byte[] sealed = new byte[977];
        for (int i=0; i<128; ++i) {
            for(int j=0;j<raw.length;j++) raw[j]=(byte)(i+j);
            s.send(raw,sealed,System.out);
        }
        System.out.flush();
    }
}

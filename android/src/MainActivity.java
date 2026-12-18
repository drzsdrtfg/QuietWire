package app.quietwire.usb;

import android.Manifest;
import android.app.Activity;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.graphics.*;
import android.graphics.drawable.GradientDrawable;
import android.os.*;
import android.view.*;
import android.widget.*;
import static app.quietwire.usb.MicService.*;

public final class MainActivity extends Activity {
    private static final int BG=0xff111314, CARD=0xff191e1b, MINT=0xffc0fa68, INK=0xfff5f6f7,
            SUB=0xffb7bdb9, RED=0xffff858b;
    private LinearLayout body;
    private TextView status,title,help,note,section,privacy;
    private LinearLayout card;
    private String version;
    private Button primary,stop,lock;
    private Switch startMuted,raw;
    private Button quality,check;
    private Updates updates;
    private int mode;
    private long pairUntil;
    private boolean rawSupported;
    private boolean available,lastLock,lastRemote;
    private long checked,lastSecond=-1;
    private String previousDetail="";
    private Meter meter;
    private int shown=-1;
    private String displayed="";
    private final Handler timer=new Handler(Looper.getMainLooper());
    private final Runnable tick=new Runnable() {
        public void run(){ refresh();timer.postDelayed(this,state==LIVE?80:250); }
    };

    private int dp(int n){return Math.round(n*getResources().getDisplayMetrics().density);}
    private GradientDrawable shape(int color,int radius){
        GradientDrawable bg=new GradientDrawable();
        bg.setColor(color); bg.setCornerRadius(dp(radius));return bg;
    }
    private void add(LinearLayout parent,View child,int margin,int height) {
        LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(-1,height>0 ? dp(height) : -2);
        lp.topMargin=dp(margin);parent.addView(child,lp);
    }
    private TextView text(LinearLayout parent,String value,int size,int color,int margin,boolean bold) {
        TextView v=new TextView(this);
        v.setText(value);v.setTextColor(color);v.setTextSize(size);
        v.setLineSpacing(dp(2),1);
        if(bold)v.setTypeface(Typeface.DEFAULT_BOLD);
        add(parent,v,margin,0);return v;
    }
    private Button button(String value,int color,int fg,int gap){
        Button b=new Button(this);
        b.setAllCaps(false); b.setText(value);b.setTextSize(17);b.setTypeface(Typeface.DEFAULT_BOLD);
        b.setBackground(new android.graphics.drawable.RippleDrawable(android.content.res.ColorStateList.valueOf(0x33ffffff),shape(color,16),null));b.setTextColor(fg);b.setFilterTouchesWhenObscured(true);
        b.setPadding(dp(16),dp(10),dp(16),dp(10));b.setMinHeight(dp(54));
        b.setMinimumHeight(dp(54));b.setElevation(0);b.setStateListAnimator(null);
        add(body,b,gap,0);return b;
    }
    private Switch setting(String label,String key){
        Switch toggle=new Switch(this);
        toggle.setText(label);toggle.setTextSize(16);toggle.setTextColor(INK);
        toggle.setChecked(getPreferences(MODE_PRIVATE).getBoolean(key,false));
        toggle.setOnCheckedChangeListener((v,checked)->getPreferences(MODE_PRIVATE).edit().putBoolean(key,checked).apply());
        toggle.setFilterTouchesWhenObscured(true);
        toggle.setPadding(dp(16),0,dp(16),0);
        toggle.setBackground(shape(0xff191c1e,14));toggle.setMinHeight(dp(54));
        toggle.setThumbTintList(new android.content.res.ColorStateList(new int[][]{{android.R.attr.state_checked},{}},new int[]{MINT,SUB}));
        toggle.setTrackTintList(new android.content.res.ColorStateList(new int[][]{{android.R.attr.state_checked},{}},new int[]{0xff536d33,0xff3d4347}));
        add(body,toggle,6,0);
        return toggle;
    }
    private final class Meter extends View {
        final Paint paint=new Paint(Paint.ANTI_ALIAS_FLAG);
        float level;
        final Path ribbon=new Path();
        Meter(){super(MainActivity.this);}
        protected void onDraw(Canvas c) {
            int tint=state==MUTED?RED:MINT;
            float unit=getResources().getDisplayMetrics().density;
            level=state==LIVE?Math.max(level*.72f,(float)Math.sqrt(peak/32768f)):0;
            float w=getWidth()/unit;
            c.save();
            c.scale(unit,unit);
            c.translate(0,84);
            paint.setStyle(Paint.Style.STROKE);
            paint.setStrokeWidth(1);
            paint.setColor(tint);
            for(int i=0;i<24;i++){
                float p=i/23f;
                paint.setAlpha(25+Math.abs(i-11)*7);
                ribbon.reset();
                for(int j=0;j<=110;j++){
                    float x=j/110f;
                    float y=(float)(Math.sin(x*12.7-0.8+p*2.7)*(18+12*Math.sin(x*8+p))+
                        (p-.5)*39*Math.cos(x*7+.7));
                    y*=state==LIVE?.35f+level*1.35f:1;
                    if(j==0)ribbon.moveTo(0,y);else ribbon.lineTo(x*w,y);
                }
                c.drawPath(ribbon,paint);
            }
            c.translate(w*.5f,0);
            paint.setStyle(Paint.Style.FILL);
            paint.setColor(CARD);c.drawCircle(0,0,66,paint);
            paint.setColor(tint);paint.setAlpha(22);c.drawCircle(0,0,66,paint);
            paint.setAlpha(58);c.drawCircle(0,0,58,paint);
            paint.setAlpha(255);c.drawCircle(0,0,50,paint);
            paint.setStyle(Paint.Style.STROKE);
            paint.setStrokeCap(Paint.Cap.ROUND);paint.setStrokeWidth(4);
            paint.setColor(BG);
            c.drawRoundRect(-9,-22,9,7,9,9,paint);
            c.drawArc(-17,-18,17,16,0,180,false,paint);
            c.drawLine(-17,-1,-17,-5,paint);c.drawLine(17,-1,17,-5,paint);
            c.drawLine(0,16,0,23,paint);c.drawLine(-8,23,8,23,paint);
            if(state==MUTED){
                paint.setColor(tint);paint.setStrokeWidth(10);c.drawLine(-21,-22,21,20,paint);
                paint.setColor(BG);paint.setStrokeWidth(4);c.drawLine(-21,-22,21,20,paint);
            }
            c.restore();
        }
    }

    protected void onCreate(Bundle b) {
        super.onCreate(b);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
        ScrollView root=new ScrollView(this);
        root.setBackgroundColor(BG);
        root.setOnApplyWindowInsetsListener((v,insets)->{
            v.setPadding(insets.getSystemWindowInsetLeft(),insets.getSystemWindowInsetTop(),
                  insets.getSystemWindowInsetRight(),insets.getSystemWindowInsetBottom());
            return insets;
        });
        body=new LinearLayout(this);body.setOrientation(LinearLayout.VERTICAL);
        body.setPadding(dp(20),dp(16),dp(20),dp(28));root.addView(body);
        try{version=getPackageManager().getPackageInfo(getPackageName(),0).versionName;}
        catch(PackageManager.NameNotFoundException e){version="";}
        TextView brand=text(body,"QuietWire",23,INK,0,true);
        android.graphics.drawable.Drawable logo=getDrawable(R.drawable.wave).mutate();
        logo.setTint(MINT);logo.setBounds(0,0,dp(32),dp(32));
        brand.setCompoundDrawables(logo,null,null,null);brand.setCompoundDrawablePadding(dp(10));
        LinearLayout header=new LinearLayout(this);header.setGravity(Gravity.CENTER_VERTICAL);
        body.removeView(brand);
        header.addView(brand,new LinearLayout.LayoutParams(0,-2,1));
        TextView tag=new TextView(this);tag.setText("v"+version);tag.setTextSize(13);tag.setTextColor(MINT);
        tag.setPadding(dp(12),dp(5),dp(12),dp(5));tag.setBackground(shape(0xff253020,14));
        header.addView(tag);add(body,header,0,0);
        card=new LinearLayout(this);card.setOrientation(LinearLayout.VERTICAL);
        GradientDrawable surface=shape(CARD,24);surface.setStroke(dp(1),0xff343b30);
        card.setBackground(surface);card.setPadding(dp(1),dp(1),dp(1),dp(17));add(body,card,16,0);
        meter=new Meter();add(card,meter,0,161);
        title=text(card,"",28,INK,2,true);
        title.setGravity(Gravity.CENTER);
        status=text(card,"",17,INK,6,true);status.setGravity(Gravity.CENTER);
        help=text(body,"",16,SUB,14,false);
        help.setGravity(Gravity.CENTER);help.setPadding(dp(6),0,dp(6),0);
        primary=button("Pair with PC",MINT,BG,18);
        lock=button("Mute on phone",MINT,BG,16);
        lock.setOnClickListener(v->{if(current!=null)current.toggleLock();});
        stop=button("Stop",CARD,RED,12);
        note=text(body,"",14,SUB,12,false);note.setGravity(Gravity.CENTER);
        mode=getPreferences(MODE_PRIVATE).getInt("mode",getPreferences(MODE_PRIVATE).getBoolean("lossless",false)?2:0);
        section=text(body,"AUDIO",12,SUB,22,true);section.setLetterSpacing(0.13f);
        quality=button("",0xff202427,INK,9);
        quality.setTextSize(15);
        quality.setOnClickListener(v->{
            String[] options={"Voice  ·  48 kHz, standard USB use",
                    "Protected  ·  24 kHz, recovers short USB losses",
                    "Lossless  ·  48 kHz, higher USB use"};
            new android.app.AlertDialog.Builder(this).setTitle("Audio transfer")
                .setSingleChoiceItems(options,mode,(dialog,choice)->{
                    mode=choice;
                    getPreferences(MODE_PRIVATE).edit().putInt("mode",mode).apply();
                    shown=-1;
                    dialog.dismiss();
                }).setNegativeButton("Cancel",null).show();
        });
        startMuted=setting("Start muted","startMuted");
        rawSupported="true".equalsIgnoreCase(getSystemService(android.media.AudioManager.class)
                .getProperty(android.media.AudioManager.PROPERTY_SUPPORT_AUDIO_SOURCE_UNPROCESSED));
        raw=setting("Use unprocessed phone mic","raw");
        check=button("Check GitHub for updates",0xff222b21,MINT,16);
        privacy=text(body,"Privacy & permissions",14,SUB,8,true);
        privacy.setPadding(dp(8),dp(12),dp(8),dp(12));privacy.setGravity(Gravity.CENTER);
        privacy.setOnClickListener(v->new android.app.AlertDialog.Builder(this)
            .setTitle("QuietWire "+version)
            .setMessage("Microphone and USB\nYour phone sends audio to the paired PC over USB after you confirm the codes. QuietWire does not save recordings.\n\nBackground use\nThe microphone service and wake lock keep your session running when the screen is off. Notifications give you a Stop button.\n\nUpdates\nOnly tapping Check GitHub for updates contacts GitHub. QuietWire requests installation only for its own verified update. Android asks for your approval.")
            .setPositiveButton("Done",null).show());
        check.setTextSize(15);
        updates=new Updates(this,check,primary);
        check.setOnClickListener(v->{pairUntil=0;updates.check();});
        primary.setOnClickListener(v->{
            if (shown==VERIFY && current!=null) current.approve(displayed);
            else if(shown==IDLE && current==null) {
                if(UsbLink.find(this)!=null)prepare();
                else chooseMidi();
            }
        });
        stop.setOnClickListener(v->{if(current!=null) current.stopMic();});
        setContentView(root);
    }

    private void chooseMidi(){
        // Only continue a setup explicitly requested here, when the user returns.
        pairUntil=SystemClock.elapsedRealtime()+120000;
        Intent[] paths={
            new Intent("android.settings.USB_SETTINGS").setPackage("com.android.settings"),
            new Intent("android.settings.CONNECTED_DEVICE_SETTINGS").setPackage("com.android.settings"),
            new Intent().setClassName("com.android.settings","com.android.settings.Settings$ConnectedDeviceDashboardActivity")
        };
        for(Intent path:paths)try{
            startActivity(path);
            Toast.makeText(this,"Choose USB → MIDI, then return to QuietWire",Toast.LENGTH_LONG).show();
            return;
        }catch(RuntimeException unavailable){}
        new android.app.AlertDialog.Builder(this).setTitle("Choose MIDI on your phone")
                .setMessage("With your phone plugged in, swipe down and tap the USB charging notification. Select MIDI under Use USB for. Return here to pair.")
                .setPositiveButton("Got it",null)
                .setNegativeButton("Cancel",(d,i)->pairUntil=0).setOnCancelListener(d->pairUntil=0).show();
    }

    private void prepare() {
        pairUntil=0;
        if(updates.busy())return;
        if(checkSelfPermission(Manifest.permission.RECORD_AUDIO)!=PackageManager.PERMISSION_GRANTED ||
           (Build.VERSION.SDK_INT>=33 && !getPreferences(MODE_PRIVATE).getBoolean("asked",false))) {
            getPreferences(MODE_PRIVATE).edit().putBoolean("asked",true).apply();
            requestPermissions(Build.VERSION.SDK_INT>=33 ?
                    new String[]{Manifest.permission.RECORD_AUDIO,Manifest.permission.POST_NOTIFICATIONS} :
                    new String[]{Manifest.permission.RECORD_AUDIO},1);
            return;
        }
        try {startForegroundService(new Intent(this,MicService.class).putExtra("muted",startMuted.isChecked()).putExtra("lossless",mode==2)
                .putExtra("protect",mode==1).putExtra("raw",rawSupported && raw.isChecked()));}
        catch(RuntimeException e) {detail="Could not start. Check microphone permissions.";shown=-1;}
    }
    public void onRequestPermissionsResult(int request,String[] names,int[] results){
        super.onRequestPermissionsResult(request,names,results);
        if(request==1 && checkSelfPermission(Manifest.permission.RECORD_AUDIO)==PackageManager.PERMISSION_GRANTED)
            prepare();
        else {detail="Enable microphone permission in Android settings to continue.";shown=-1;}
    }
    private void refresh() {
        int now=state;
        long time=SystemClock.elapsedRealtime();
        if(now==IDLE && (shown!=now || time-checked>=900)){
            checked=time;
            boolean found=UsbLink.find(this)!=null;
            if(found!=available){available=found;shown=-1;}
            if(found && time<pairUntil && hasWindowFocus() && current==null)prepare();
        }
        boolean active=now==LIVE || now==MUTED;
        long second=active?Math.max(0,(time-connectedAt)/1000):0;
        if(now==LIVE || shown!=now) meter.invalidate();
        if(now==shown && displayed.equals(code) && previousDetail.equals(detail) &&
                lastSecond==second && lastLock==phoneLock && lastRemote==remotePaused)return;
        if(shown!=now){
            GradientDrawable surface=shape(now==MUTED?0xff261b20:CARD,24);
            surface.setStroke(dp(1),now==MUTED?0xff573337:0xff343b30);card.setBackground(surface);
        }
        shown=now;lastSecond=second;lastLock=phoneLock;lastRemote=remotePaused;
        displayed=code;previousDetail=detail;
        status.setTextColor(now==MUTED?RED:MINT);
        status.setTextSize(now==VERIFY?34:16);
        String elapsed=String.format(java.util.Locale.ROOT,"%02d:%02d",second/60,second%60);
        status.setText(active?elapsed+"    /    "+(fullQuality?"Lossless 48 kHz":protectedAudio?"Protected 24 kHz":"Voice 48 kHz"):
            now==VERIFY?displayed:now==IDLE && !available?"USB MIDI not detected":"USB MIDI connected");
        title.setText(now==IDLE?(available?"Ready to pair":"Set up USB"):now==READY?"Waiting for PC":
            now==VERIFY?"Check both codes":now==MUTED?(phoneLock?"Muted on phone":"Muted on PC"):"Mic live");
        help.setText(now==IDLE?(available?"Open QuietWire on your PC, then pair below.":
            "Plug in the cable. Choose USB → MIDI and return here. USB debugging can stay off."):
            now==READY?"Keep QuietWire open on your PC. Your microphone stays off until you confirm.":
            now==VERIFY?"Continue only if this code matches your PC. Otherwise tap Stop.":
            now==MUTED?(phoneLock?"Only this phone can release its mute.":"Check QuietWire on your PC to resume."):
            "Tap AltGr on your PC or mute here. You can lock this screen.");
        startMuted.setVisibility(now==IDLE?View.VISIBLE:View.GONE);
        check.setVisibility(now==IDLE?View.VISIBLE:View.GONE);
        section.setVisibility(now==IDLE?View.VISIBLE:View.GONE);
        privacy.setVisibility(now==IDLE?View.VISIBLE:View.GONE);
        quality.setVisibility(now==IDLE?View.VISIBLE:View.GONE);
        quality.setText("Transfer   ·   "+(mode==0?"Voice 48 kHz":mode==1?"Protected 24 kHz":"Lossless 48 kHz")+"    ▾");
        raw.setVisibility(now==IDLE && rawSupported?View.VISIBLE:View.GONE);
        primary.setVisibility(now==IDLE || now==VERIFY ? View.VISIBLE:View.GONE);
        primary.setText(now==VERIFY?(phoneLock?"Codes match · Join muted":"Codes match · Start mic"):
                available?"Pair with PC":"Choose MIDI & pair");
        lock.setVisibility(active?View.VISIBLE:View.GONE);
        lock.setText(phoneLock?"Release phone mute":"Mute on phone");
        stop.setVisibility(now==IDLE?View.GONE:View.VISIBLE);
        note.setText(now==IDLE && !detail.isEmpty()?detail:now==IDLE?(mode==1?"Protected needs QuietWire 1.2 on Windows.":"Mic off until you confirm the codes"):
            (active && rawActive?"Unprocessed phone mic   ·   ":"")+"Tap Stop to end this session.");
    }
    protected void onResume(){super.onResume();updates.resume();shown=-1;tick.run();}
    protected void onDestroy(){updates.close();super.onDestroy();}
    protected void onPause(){updates.pause();timer.removeCallbacks(tick);super.onPause();}
}

//! The launcher's pictures, drawn here at the start from SVG text: the repository takes no
//! image files (docs/asset-policy.md), and these are our own drawings, not the game's.

/// The Vice City sunset behind the window (1100x700).
const BACKGROUND: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="1100" height="700" viewBox="0 0 1100 700">
<defs>
<linearGradient id="sk" x1="0" y1="0" x2="0" y2="1">
<stop offset="0" stop-color="#170834"/>
<stop offset=".32" stop-color="#4E1768"/>
<stop offset=".56" stop-color="#C2306F"/>
<stop offset=".68" stop-color="#FF7A55"/>
<stop offset=".745" stop-color="#FFC46B"/>
</linearGradient>
<linearGradient id="sn" x1="0" y1="0" x2="0" y2="1">
<stop offset="0" stop-color="#FFF1B0"/>
<stop offset=".5" stop-color="#FFC060"/>
<stop offset="1" stop-color="#FF6E6E"/>
</linearGradient>
<linearGradient id="wt" x1="0" y1="0" x2="0" y2="1">
<stop offset="0" stop-color="#8A2C6A"/>
<stop offset="1" stop-color="#2B0C38"/>
</linearGradient>
<linearGradient id="sd" x1="0" y1="0" x2="0" y2="1">
<stop offset="0" stop-color="#B8507A"/>
<stop offset="1" stop-color="#4A163F"/>
</linearGradient>
<radialGradient id="gl" cx=".69" cy=".72" r=".55">
<stop offset="0" stop-color="#FFB46B" stop-opacity=".55"/>
<stop offset="1" stop-color="#FFB46B" stop-opacity="0"/>
</radialGradient>
</defs>
<rect width="1100" height="700" fill="url(#sk)"/>
<rect width="1100" height="700" fill="url(#gl)"/>
<circle cx="720" cy="500" r="135" fill="url(#sn)"/>
<rect x="420" y="250" width="380" height="7" rx="3.5" fill="#FF8FB8" opacity="0.35"/>
<rect x="520" y="268" width="260" height="5" rx="2.5" fill="#FFB38A" opacity="0.35"/>
<rect x="120" y="180" width="300" height="6" rx="3.0" fill="#C2508E" opacity="0.3"/>
<rect x="700" y="330" width="330" height="8" rx="4.0" fill="#FFB070" opacity="0.4"/>
<rect x="780" y="352" width="200" height="5" rx="2.5" fill="#FFD08A" opacity="0.45"/>
<rect x="250" y="390" width="260" height="6" rx="3.0" fill="#FF9B7A" opacity="0.3"/>
<rect x="600" y="410" width="180" height="4" rx="2.0" fill="#FFD08A" opacity="0.4"/>
<g fill="#B35A9A" opacity=".5">
<path d="M200 520l60-36 40 20 70-50 60 40 40-14 50 40z"/>
</g>
<g fill="#3A1446">
<rect x="330" y="460" width="48" height="60" />
<rect x="380" y="480" width="48" height="40" />
<rect x="434" y="440" width="34" height="80" />
<rect x="474" y="430" width="40" height="90" />
<rect x="514" y="480" width="22" height="40" />
<rect x="540" y="430" width="40" height="90" />
<rect x="582" y="380" width="28" height="140" />
<rect x="593.0" y="366" width="6" height="14"/>
<rect x="586" y="374" width="20" height="6"/>
<rect x="610" y="460" width="40" height="60" />
<rect x="650" y="350" width="34" height="170" />
<rect x="664.0" y="336" width="6" height="14"/>
<rect x="654" y="344" width="26" height="6"/>
<rect x="688" y="460" width="48" height="60" />
<rect x="740" y="480" width="22" height="40" />
<rect x="766" y="350" width="22" height="170" />
<rect x="774.0" y="336" width="6" height="14"/>
<rect x="770" y="344" width="14" height="6"/>
<rect x="794" y="380" width="48" height="140" />
<rect x="815.0" y="366" width="6" height="14"/>
<rect x="798" y="374" width="40" height="6"/>
<rect x="844" y="350" width="48" height="170" />
<rect x="865.0" y="336" width="6" height="14"/>
<rect x="848" y="344" width="40" height="6"/>
<rect x="892" y="410" width="48" height="110" />
<rect x="913.0" y="396" width="6" height="14"/>
<rect x="946" y="440" width="48" height="80" />
<rect x="996" y="350" width="48" height="170" />
<rect x="1017.0" y="336" width="6" height="14"/>
<rect x="1000" y="344" width="40" height="6"/>
<rect x="1044" y="460" width="34" height="60" />
<rect x="1082" y="480" width="28" height="40" />
</g>
<g fill="#FFC46B" opacity=".75">
<rect x="348" y="468" width="3" height="4"/>
<rect x="348" y="486" width="3" height="4"/>
<rect x="362" y="495" width="3" height="4"/>
<rect x="348" y="504" width="3" height="4"/>
<rect x="355" y="504" width="3" height="4"/>
<rect x="348" y="513" width="3" height="4"/>
<rect x="412" y="488" width="3" height="4"/>
<rect x="391" y="497" width="3" height="4"/>
<rect x="419" y="506" width="3" height="4"/>
<rect x="384" y="515" width="3" height="4"/>
<rect x="452" y="448" width="3" height="4"/>
<rect x="445" y="457" width="3" height="4"/>
<rect x="438" y="466" width="3" height="4"/>
<rect x="452" y="475" width="3" height="4"/>
<rect x="459" y="484" width="3" height="4"/>
<rect x="438" y="502" width="3" height="4"/>
<rect x="438" y="511" width="3" height="4"/>
<rect x="499" y="438" width="3" height="4"/>
<rect x="506" y="465" width="3" height="4"/>
<rect x="485" y="474" width="3" height="4"/>
<rect x="492" y="474" width="3" height="4"/>
<rect x="506" y="474" width="3" height="4"/>
<rect x="506" y="483" width="3" height="4"/>
<rect x="478" y="492" width="3" height="4"/>
<rect x="499" y="501" width="3" height="4"/>
<rect x="478" y="510" width="3" height="4"/>
<rect x="499" y="510" width="3" height="4"/>
<rect x="525" y="506" width="3" height="4"/>
<rect x="525" y="515" width="3" height="4"/>
<rect x="558" y="438" width="3" height="4"/>
<rect x="544" y="456" width="3" height="4"/>
<rect x="544" y="465" width="3" height="4"/>
<rect x="551" y="474" width="3" height="4"/>
<rect x="558" y="474" width="3" height="4"/>
<rect x="551" y="483" width="3" height="4"/>
<rect x="558" y="483" width="3" height="4"/>
<rect x="572" y="483" width="3" height="4"/>
<rect x="544" y="501" width="3" height="4"/>
<rect x="558" y="501" width="3" height="4"/>
<rect x="551" y="510" width="3" height="4"/>
<rect x="558" y="510" width="3" height="4"/>
<rect x="572" y="510" width="3" height="4"/>
<rect x="593" y="406" width="3" height="4"/>
<rect x="586" y="424" width="3" height="4"/>
<rect x="586" y="442" width="3" height="4"/>
<rect x="593" y="451" width="3" height="4"/>
<rect x="586" y="469" width="3" height="4"/>
<rect x="593" y="469" width="3" height="4"/>
<rect x="586" y="478" width="3" height="4"/>
<rect x="593" y="478" width="3" height="4"/>
<rect x="600" y="478" width="3" height="4"/>
<rect x="593" y="487" width="3" height="4"/>
<rect x="586" y="505" width="3" height="4"/>
<rect x="628" y="468" width="3" height="4"/>
<rect x="642" y="468" width="3" height="4"/>
<rect x="614" y="477" width="3" height="4"/>
<rect x="628" y="477" width="3" height="4"/>
<rect x="614" y="495" width="3" height="4"/>
<rect x="642" y="495" width="3" height="4"/>
<rect x="635" y="513" width="3" height="4"/>
<rect x="661" y="376" width="3" height="4"/>
<rect x="661" y="394" width="3" height="4"/>
<rect x="654" y="421" width="3" height="4"/>
<rect x="668" y="421" width="3" height="4"/>
<rect x="675" y="421" width="3" height="4"/>
<rect x="654" y="430" width="3" height="4"/>
<rect x="668" y="430" width="3" height="4"/>
<rect x="675" y="430" width="3" height="4"/>
<rect x="654" y="439" width="3" height="4"/>
<rect x="675" y="448" width="3" height="4"/>
<rect x="661" y="466" width="3" height="4"/>
<rect x="661" y="484" width="3" height="4"/>
<rect x="668" y="493" width="3" height="4"/>
<rect x="668" y="502" width="3" height="4"/>
<rect x="654" y="511" width="3" height="4"/>
<rect x="713" y="468" width="3" height="4"/>
<rect x="720" y="468" width="3" height="4"/>
<rect x="727" y="468" width="3" height="4"/>
<rect x="706" y="477" width="3" height="4"/>
<rect x="720" y="477" width="3" height="4"/>
<rect x="699" y="486" width="3" height="4"/>
<rect x="720" y="486" width="3" height="4"/>
<rect x="692" y="495" width="3" height="4"/>
<rect x="713" y="495" width="3" height="4"/>
<rect x="720" y="495" width="3" height="4"/>
<rect x="713" y="504" width="3" height="4"/>
<rect x="751" y="488" width="3" height="4"/>
<rect x="744" y="506" width="3" height="4"/>
<rect x="770" y="358" width="3" height="4"/>
<rect x="770" y="394" width="3" height="4"/>
<rect x="777" y="412" width="3" height="4"/>
<rect x="770" y="439" width="3" height="4"/>
<rect x="777" y="448" width="3" height="4"/>
<rect x="798" y="388" width="3" height="4"/>
<rect x="805" y="388" width="3" height="4"/>
<rect x="812" y="388" width="3" height="4"/>
<rect x="819" y="388" width="3" height="4"/>
<rect x="833" y="388" width="3" height="4"/>
<rect x="798" y="397" width="3" height="4"/>
<rect x="826" y="397" width="3" height="4"/>
<rect x="805" y="406" width="3" height="4"/>
<rect x="826" y="406" width="3" height="4"/>
<rect x="833" y="406" width="3" height="4"/>
<rect x="798" y="424" width="3" height="4"/>
<rect x="812" y="451" width="3" height="4"/>
<rect x="812" y="460" width="3" height="4"/>
<rect x="819" y="460" width="3" height="4"/>
<rect x="798" y="469" width="3" height="4"/>
<rect x="812" y="469" width="3" height="4"/>
<rect x="819" y="487" width="3" height="4"/>
<rect x="826" y="487" width="3" height="4"/>
<rect x="805" y="496" width="3" height="4"/>
<rect x="798" y="505" width="3" height="4"/>
<rect x="812" y="505" width="3" height="4"/>
<rect x="819" y="505" width="3" height="4"/>
<rect x="798" y="514" width="3" height="4"/>
<rect x="812" y="514" width="3" height="4"/>
<rect x="819" y="514" width="3" height="4"/>
<rect x="826" y="514" width="3" height="4"/>
<rect x="833" y="514" width="3" height="4"/>
<rect x="862" y="385" width="3" height="4"/>
<rect x="855" y="394" width="3" height="4"/>
<rect x="883" y="403" width="3" height="4"/>
<rect x="855" y="412" width="3" height="4"/>
<rect x="883" y="421" width="3" height="4"/>
<rect x="869" y="430" width="3" height="4"/>
<rect x="876" y="430" width="3" height="4"/>
<rect x="848" y="439" width="3" height="4"/>
<rect x="855" y="439" width="3" height="4"/>
<rect x="848" y="448" width="3" height="4"/>
<rect x="855" y="448" width="3" height="4"/>
<rect x="883" y="448" width="3" height="4"/>
<rect x="883" y="466" width="3" height="4"/>
<rect x="876" y="475" width="3" height="4"/>
<rect x="848" y="484" width="3" height="4"/>
<rect x="876" y="484" width="3" height="4"/>
<rect x="862" y="493" width="3" height="4"/>
<rect x="876" y="493" width="3" height="4"/>
<rect x="883" y="493" width="3" height="4"/>
<rect x="883" y="502" width="3" height="4"/>
<rect x="896" y="418" width="3" height="4"/>
<rect x="896" y="427" width="3" height="4"/>
<rect x="917" y="427" width="3" height="4"/>
<rect x="924" y="427" width="3" height="4"/>
<rect x="903" y="436" width="3" height="4"/>
<rect x="917" y="436" width="3" height="4"/>
<rect x="931" y="445" width="3" height="4"/>
<rect x="924" y="454" width="3" height="4"/>
<rect x="931" y="454" width="3" height="4"/>
<rect x="903" y="463" width="3" height="4"/>
<rect x="910" y="463" width="3" height="4"/>
<rect x="910" y="481" width="3" height="4"/>
<rect x="903" y="490" width="3" height="4"/>
<rect x="917" y="490" width="3" height="4"/>
<rect x="910" y="508" width="3" height="4"/>
<rect x="957" y="448" width="3" height="4"/>
<rect x="964" y="448" width="3" height="4"/>
<rect x="985" y="448" width="3" height="4"/>
<rect x="950" y="457" width="3" height="4"/>
<rect x="978" y="457" width="3" height="4"/>
<rect x="957" y="466" width="3" height="4"/>
<rect x="957" y="475" width="3" height="4"/>
<rect x="971" y="475" width="3" height="4"/>
<rect x="985" y="484" width="3" height="4"/>
<rect x="950" y="493" width="3" height="4"/>
<rect x="964" y="493" width="3" height="4"/>
<rect x="985" y="493" width="3" height="4"/>
<rect x="985" y="502" width="3" height="4"/>
<rect x="985" y="511" width="3" height="4"/>
<rect x="1021" y="358" width="3" height="4"/>
<rect x="1000" y="367" width="3" height="4"/>
<rect x="1007" y="367" width="3" height="4"/>
<rect x="1021" y="385" width="3" height="4"/>
<rect x="1007" y="403" width="3" height="4"/>
<rect x="1021" y="403" width="3" height="4"/>
<rect x="1028" y="403" width="3" height="4"/>
<rect x="1028" y="412" width="3" height="4"/>
<rect x="1035" y="412" width="3" height="4"/>
<rect x="1000" y="430" width="3" height="4"/>
<rect x="1014" y="430" width="3" height="4"/>
<rect x="1007" y="448" width="3" height="4"/>
<rect x="1007" y="457" width="3" height="4"/>
<rect x="1035" y="475" width="3" height="4"/>
<rect x="1014" y="484" width="3" height="4"/>
<rect x="1014" y="493" width="3" height="4"/>
<rect x="1028" y="493" width="3" height="4"/>
<rect x="1021" y="502" width="3" height="4"/>
<rect x="1028" y="502" width="3" height="4"/>
<rect x="1035" y="502" width="3" height="4"/>
<rect x="1000" y="511" width="3" height="4"/>
<rect x="1014" y="511" width="3" height="4"/>
<rect x="1048" y="468" width="3" height="4"/>
<rect x="1055" y="468" width="3" height="4"/>
<rect x="1062" y="486" width="3" height="4"/>
<rect x="1062" y="513" width="3" height="4"/>
<rect x="1086" y="488" width="3" height="4"/>
<rect x="1093" y="488" width="3" height="4"/>
</g>
<rect x="0" y="520" width="1100" height="130" fill="url(#wt)"/>
<rect x="0" y="536" width="1100" height="4" fill="#3A1446"/>
<rect x="10" y="527" width="2" height="10" fill="#3A1446"/>
<circle cx="11" cy="527" r="1.6" fill="#FFE3A0"/>
<rect x="56" y="527" width="2" height="10" fill="#3A1446"/>
<circle cx="57" cy="527" r="1.6" fill="#FFE3A0"/>
<rect x="102" y="527" width="2" height="10" fill="#3A1446"/>
<circle cx="103" cy="527" r="1.6" fill="#FFE3A0"/>
<rect x="148" y="527" width="2" height="10" fill="#3A1446"/>
<circle cx="149" cy="527" r="1.6" fill="#FFE3A0"/>
<rect x="194" y="527" width="2" height="10" fill="#3A1446"/>
<circle cx="195" cy="527" r="1.6" fill="#FFE3A0"/>
<rect x="240" y="527" width="2" height="10" fill="#3A1446"/>
<circle cx="241" cy="527" r="1.6" fill="#FFE3A0"/>
<rect x="286" y="527" width="2" height="10" fill="#3A1446"/>
<circle cx="287" cy="527" r="1.6" fill="#FFE3A0"/>
<rect x="332" y="527" width="2" height="10" fill="#3A1446"/>
<circle cx="333" cy="527" r="1.6" fill="#FFE3A0"/>
<rect x="378" y="527" width="2" height="10" fill="#3A1446"/>
<circle cx="379" cy="527" r="1.6" fill="#FFE3A0"/>
<rect x="424" y="527" width="2" height="10" fill="#3A1446"/>
<circle cx="425" cy="527" r="1.6" fill="#FFE3A0"/>
<rect x="470" y="527" width="2" height="10" fill="#3A1446"/>
<circle cx="471" cy="527" r="1.6" fill="#FFE3A0"/>
<rect x="516" y="527" width="2" height="10" fill="#3A1446"/>
<circle cx="517" cy="527" r="1.6" fill="#FFE3A0"/>
<rect x="562" y="527" width="2" height="10" fill="#3A1446"/>
<circle cx="563" cy="527" r="1.6" fill="#FFE3A0"/>
<rect x="608" y="527" width="2" height="10" fill="#3A1446"/>
<circle cx="609" cy="527" r="1.6" fill="#FFE3A0"/>
<rect x="654" y="527" width="2" height="10" fill="#3A1446"/>
<circle cx="655" cy="527" r="1.6" fill="#FFE3A0"/>
<rect x="700" y="527" width="2" height="10" fill="#3A1446"/>
<circle cx="701" cy="527" r="1.6" fill="#FFE3A0"/>
<rect x="746" y="527" width="2" height="10" fill="#3A1446"/>
<circle cx="747" cy="527" r="1.6" fill="#FFE3A0"/>
<rect x="792" y="527" width="2" height="10" fill="#3A1446"/>
<circle cx="793" cy="527" r="1.6" fill="#FFE3A0"/>
<rect x="838" y="527" width="2" height="10" fill="#3A1446"/>
<circle cx="839" cy="527" r="1.6" fill="#FFE3A0"/>
<rect x="884" y="527" width="2" height="10" fill="#3A1446"/>
<circle cx="885" cy="527" r="1.6" fill="#FFE3A0"/>
<rect x="930" y="527" width="2" height="10" fill="#3A1446"/>
<circle cx="931" cy="527" r="1.6" fill="#FFE3A0"/>
<rect x="976" y="527" width="2" height="10" fill="#3A1446"/>
<circle cx="977" cy="527" r="1.6" fill="#FFE3A0"/>
<rect x="1022" y="527" width="2" height="10" fill="#3A1446"/>
<circle cx="1023" cy="527" r="1.6" fill="#FFE3A0"/>
<rect x="1068" y="527" width="2" height="10" fill="#3A1446"/>
<circle cx="1069" cy="527" r="1.6" fill="#FFE3A0"/>
<rect x="660.0" y="528" width="200" height="3" rx="1.5" fill="#FFD37A" opacity=".8"/>
<rect x="680.0" y="540" width="160" height="3" rx="1.5" fill="#FFB070" opacity=".8"/>
<rect x="665.0" y="552" width="190" height="3" rx="1.5" fill="#FF8A5C" opacity=".8"/>
<rect x="700.0" y="566" width="120" height="3" rx="1.5" fill="#FF6E8A" opacity=".8"/>
<rect x="690.0" y="580" width="140" height="3" rx="1.5" fill="#E8507F" opacity=".8"/>
<rect x="720.0" y="596" width="80" height="3" rx="1.5" fill="#C23C78" opacity=".8"/>
<path d="M0 640Q300 606 620 618T1100 600V700H0z" fill="url(#sd)"/>
<path d="M0 640Q300 606 620 618T1100 600" stroke="#FFD08A" stroke-width="2" fill="none" opacity=".6"/>
<g fill="#12051B">
<path d="M610 300l8 4 8-4-8 1zM640 286l6 3 6-3-6 1zM585 318l5 3 5-3-5 1z"/>
</g>
<path d="M1040 700Q1070 437.5 985 175" stroke="#12051B" stroke-width="11" fill="none" stroke-linecap="round"/>
<path transform="translate(985 175) scale(1.25)" d="M0 0c-40-20-85-12-115 12 35-6 70 0 115-12zm0 0c30-34 75-44 112-30-38 6-70 14-112 30zm0 0c-10-40-40-60-72-62 25 18 44 36 72 62zm0 0c38-6 76 12 96 44-32-18-58-30-96-44zm0 0c-36 8-62 34-70 70 18-28 40-48 70-70zm0 0c-30 4-58 22-74 48 22-20 46-36 74-48z" fill="#12051B"/>
<path d="M930 700Q905 500.0 905 300" stroke="#12051B" stroke-width="8" fill="none" stroke-linecap="round"/>
<path transform="translate(905 300) scale(0.95)" d="M0 0c-40-20-85-12-115 12 35-6 70 0 115-12zm0 0c30-34 75-44 112-30-38 6-70 14-112 30zm0 0c-10-40-40-60-72-62 25 18 44 36 72 62zm0 0c38-6 76 12 96 44-32-18-58-30-96-44zm0 0c-36 8-62 34-70 70 18-28 40-48 70-70zm0 0c-30 4-58 22-74 48 22-20 46-36 74-48z" fill="#12051B"/>
<path d="M1085 700Q1095 530.0 1070 360" stroke="#12051B" stroke-width="7" fill="none" stroke-linecap="round"/>
<path transform="translate(1070 360) scale(0.8)" d="M0 0c-40-20-85-12-115 12 35-6 70 0 115-12zm0 0c30-34 75-44 112-30-38 6-70 14-112 30zm0 0c-10-40-40-60-72-62 25 18 44 36 72 62zm0 0c38-6 76 12 96 44-32-18-58-30-96-44zm0 0c-36 8-62 34-70 70 18-28 40-48 70-70zm0 0c-30 4-58 22-74 48 22-20 46-36 74-48z" fill="#12051B"/>
<path d="M60 700Q30 515.0 95 330" stroke="#12051B" stroke-width="8" fill="none" stroke-linecap="round"/>
<path transform="translate(95 330) scale(0.9)" d="M0 0c-40-20-85-12-115 12 35-6 70 0 115-12zm0 0c30-34 75-44 112-30-38 6-70 14-112 30zm0 0c-10-40-40-60-72-62 25 18 44 36 72 62zm0 0c38-6 76 12 96 44-32-18-58-30-96-44zm0 0c-36 8-62 34-70 70 18-28 40-48 70-70zm0 0c-30 4-58 22-74 48 22-20 46-36 74-48z" fill="#12051B"/>
<path d="M-10 700Q15 475.0 20 250" stroke="#12051B" stroke-width="10" fill="none" stroke-linecap="round"/>
<path transform="translate(20 250) scale(1.1)" d="M0 0c-40-20-85-12-115 12 35-6 70 0 115-12zm0 0c30-34 75-44 112-30-38 6-70 14-112 30zm0 0c-10-40-40-60-72-62 25 18 44 36 72 62zm0 0c38-6 76 12 96 44-32-18-58-30-96-44zm0 0c-36 8-62 34-70 70 18-28 40-48 70-70zm0 0c-30 4-58 22-74 48 22-20 46-36 74-48z" fill="#12051B"/>
<rect width="1100" height="700" fill="#12051B" opacity=".12"/>
</svg>"##;

/// The window icon: a V on the launcher's pink-to-orange.
const ICON: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="256" height="256" viewBox="0 0 256 256"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#FF3D8B"/><stop offset="1" stop-color="#FF8A3D"/></linearGradient></defs><rect x="8" y="8" width="240" height="240" rx="64" fill="url(#g)"/><path d="M70 72L128 188L186 72" fill="none" stroke="#fff" stroke-width="30" stroke-linecap="round" stroke-linejoin="round"/></svg>"##;

/// `svg` drawn at `width` x `height`.
fn render(svg: &str, width: u32, height: u32) -> image::RgbaImage {
    let tree = resvg::usvg::Tree::from_str(svg, &resvg::usvg::Options::default())
        .expect("the built-in pictures are valid SVG");
    let mut pixmap =
        resvg::tiny_skia::Pixmap::new(width, height).expect("a picture of a sensible size");
    let size = tree.size();
    let scale = resvg::tiny_skia::Transform::from_scale(
        width as f32 / size.width(),
        height as f32 / size.height(),
    );
    resvg::render(&tree, scale, &mut pixmap.as_mut());
    // tiny-skia keeps premultiplied alpha; the pictures are opaque where it matters, but undo
    // it anyway for the icon's rounded corners.
    let mut data = pixmap.take();
    for px in data.chunks_exact_mut(4) {
        let a = px[3] as u32;
        if a > 0 && a < 255 {
            for c in &mut px[..3] {
                *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    image::RgbaImage::from_raw(width, height, data).expect("the pixmap's size")
}

pub fn background() -> image::RgbaImage {
    render(BACKGROUND, 1650, 1050)
}

pub fn icon() -> image::RgbaImage {
    render(ICON, 128, 128)
}

#[cfg(test)]
mod tests {
    #[test]
    fn pictures_draw() {
        let bg = super::background();
        // The sky is purple at the top and the sand pink at the bottom.
        let top = bg.get_pixel(10, 10);
        assert!(top[2] > top[1], "{top:?}");
        assert_eq!(super::icon().dimensions(), (128, 128));
    }
}

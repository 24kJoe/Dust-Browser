"use client";
import Link from "./site-context";
import {useSite} from "./site-context";
export default function NotFoundPage(){const {t}=useSite();return <div className="page"><div className="page-heading"><h1>{t("Lost in the dust.","الصفحة غير موجودة.","Perdido entre el polvo.")}</h1><p>{t("This page doesn't exist, or has moved.","هذه الصفحة غير موجودة أو نُقلت.","Esta página no existe o ha cambiado de dirección.")}</p><div className="route-cta"><Link className="button primary" href="/">{t("Back to home","العودة للرئيسية","Volver al inicio")}</Link></div></div></div>}
